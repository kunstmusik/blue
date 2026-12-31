//! The same worker that owns the scheduled or shared run serializes live source work.
//! Csound compilation and adoption stay in the native engine. Rust publishes
//! only after preparation and updates the sounding version from receipts.
use super::{EngineError, Peer, Request, TICK, scheduled::wire_revision};
use crate::engine::{
    DeliveryError, OrchestraApplied, OrchestraEdit, OrchestraRollback, OrchestraState,
    SharedOrchestraEdit,
    shared::wire::{
        Owner,
        orchestra::{self, Fence, Outcome, Receipt},
    },
};
use blue_data::project::{
    HistoryState, LiveOrchestraPlan, ScheduledScore, SharedLiveOrchestraPlan, SharedOrchestraBank,
    SharedOrchestraMove,
};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Instant,
};

enum Adoption<'a> {
    Move(&'a SharedOrchestraMove),
    Body(u32, &'a str),
    Owner(u32, bool, Option<OwnerFence>),
}

struct Version {
    source: String,
    request: u64,
}

// check_replacement separately verifies the startup owner, target, metering,
// dependencies and applied Score. Keep the source even after a refusal or a
// rollback. Two different assignment drafts can normalize to the same source.
struct RequestedBody {
    revision: u32,
    source: String,
    authored: Option<String>,
    history: Option<HistoryState>,
}

impl RequestedBody {
    fn new(plan: &LiveOrchestraPlan) -> Self {
        Self {
            revision: plan.score().revision,
            history: None,
            source: plan.source().into(),
            authored: plan
                .track_owner()
                .is_none()
                .then(|| plan.authored_body().into()),
        }
    }

    fn shared(plan: &SharedLiveOrchestraPlan) -> Self {
        Self {
            revision: plan.revision(),
            source: plan.source().into(),
            authored: Some(plan.authored_body().into()),
            history: Some(plan.history_state()),
        }
    }

    fn pin_shared(&mut self, next: Self) -> Result<(), DeliveryError> {
        if next.revision < self.revision
            || (next.revision == self.revision
                && (self.history != next.history
                    || self.source != next.source
                    || self.authored != next.authored))
        {
            return Err(DeliveryError::InvalidInput(
                "The shared Orchestra edit is obsolete or belongs to another history.".into(),
            ));
        }
        *self = next;
        Ok(())
    }

    fn matches(&self, candidate: &LiveOrchestraPlan) -> bool {
        self.source == candidate.source()
            && self
                .authored
                .as_deref()
                .is_none_or(|text| text == candidate.authored_body())
    }
}

// A restored assignment can already contain a committed but unapplied
// body. Apply does not change the document revision. Only that exact
// history state can publish a body at the same revision as a restoration.
struct OwnerFence {
    revision: u32,
    restored: Option<HistoryState>,
}

impl OwnerFence {
    fn rejects(&self, revision: u32, edit: &OrchestraEdit) -> bool {
        if revision != self.revision {
            return revision < self.revision;
        }
        match edit {
            OrchestraEdit::Owner(_) => true,
            OrchestraEdit::Body(plan) => self.restored.as_ref() != Some(&plan.history_state()),
        }
    }
}

struct Voice {
    active: bool,
    owner_request: u64,
    shared_owner_edit: Option<(u32, HistoryState)>,
    sounding: Version,
    previous: Option<Version>,
    requested: RequestedBody,
    last_rollback: Option<OrchestraRollback>,
}

impl Voice {
    fn new(requested: RequestedBody) -> Self {
        Self {
            active: true,
            owner_request: 0,
            shared_owner_edit: None,
            sounding: Version {
                source: requested.source.clone(),
                request: 0,
            },
            previous: None,
            requested,
            last_rollback: None,
        }
    }

    fn owner_payload(
        &self,
        fence: Fence,
        target: u32,
        active: bool,
    ) -> Result<Option<Vec<u8>>, EngineError> {
        if self.active == active {
            return Ok(None);
        }
        fence
            .change_owner(target, active.then_some(self.sounding.source.as_str()))
            .map(Some)
    }

    fn adopt_owner(&mut self, request: u64, active: bool) {
        // Native structural adoption clears the initialization predecessor.
        // Keep the confirmed source even when the assignment is absent.
        self.previous = None;
        self.active = active;
        self.owner_request = request;
    }

    fn adopt(&mut self, request: u64, source: &str) {
        self.previous = Some(std::mem::replace(
            &mut self.sounding,
            Version {
                source: source.into(),
                request,
            },
        ));
    }
}

// The performer owns one admission queue and one ordered failure log.
// Source predecessors belong to individual public instrument numbers.
pub(super) struct Session<P = LiveOrchestraPlan> {
    startup: P,
    // Keep the original bootstrap key for the entire run. A move only
    // changes its public dispatch address after confirmed adoption.
    voices: BTreeMap<u32, Voice>,
    moved: Option<Box<SharedOrchestraMove>>,
    mixer: u64,
    // The scheduled pass also fences independently published note moves.
    owner_fence: Option<OwnerFence>,
    last_request: u64,
    refused: Option<(u64, u32)>,
    revision: u64,
    failure_cursor: u64,
}

#[derive(Clone, Copy)]
enum Stage {
    Preparing,
    Withheld,
    Published,
    Cancelling { published: bool },
}

impl Stage {
    fn next(self, outcome: Outcome, cancel: bool) -> Option<Request> {
        if !matches!(
            outcome,
            Outcome::Pending | Outcome::Ready | Outcome::Submitted
        ) {
            return None;
        }
        Some(match (self, outcome) {
            (Self::Cancelling { .. }, _) => Request::OrchestraInspect,
            // A superseded Publish never reached the socket. The Ready
            // reservation still belongs to us, even if desire changes back.
            (Self::Withheld, _) => Request::OrchestraCancel,
            _ if cancel => Request::OrchestraCancel,
            (Self::Preparing, Outcome::Ready) => Request::OrchestraPublish,
            // A lost Publish reply followed by Ready leaves a reservation.
            (Self::Published, Outcome::Ready) => Request::OrchestraCancel,
            _ => Request::OrchestraInspect,
        })
    }

    fn published(self) -> bool {
        matches!(self, Self::Published | Self::Cancelling { published: true })
    }
}

impl Session<SharedOrchestraBank> {
    pub(super) fn accepts_events(&self, score: &blue_data::project::PreparedClipScore) -> bool {
        match &self.moved {
            Some(change) => change.accepts_events(score),
            None => self.startup.accepts_events(score),
        }
    }
}

impl<P> Session<P> {
    fn from_startup(plan: P, mixer: u64, voices: BTreeMap<u32, Voice>) -> Self {
        Self {
            voices,
            moved: None,
            mixer,
            owner_fence: None,
            startup: plan,
            last_request: 0,
            refused: None,
            revision: 0,
            failure_cursor: 0,
        }
    }

    fn public_target(&self, owner: u32) -> u32 {
        self.moved
            .as_ref()
            .filter(|change| change.target() == owner)
            .map_or(owner, |change| change.to())
    }

    fn check_move(&self, owner: u32, from: u32, to: u32) -> Result<(), DeliveryError> {
        if !self.voice(owner)?.active
            || self.public_target(owner) != from
            || from == to
            || (owner != from && owner != to)
            || self.voices.keys().any(|&key| self.public_target(key) == to)
        {
            return Err(DeliveryError::InvalidInput(
                "The original Orchestra owner or its vacant destination changed.".into(),
            ));
        }
        Ok(())
    }

    fn voice(&self, target: u32) -> Result<&Voice, DeliveryError> {
        self.voices
            .get(&target)
            .ok_or_else(|| DeliveryError::InvalidInput("Unknown shared Orchestra target.".into()))
    }

    fn state(&self, voice: &Voice) -> OrchestraState {
        OrchestraState {
            revision: self.revision,
            active: voice.active,
            owner_request: voice.owner_request,
            sounding_request: voice.sounding.request,
            last_rollback: voice.last_rollback,
        }
    }

    fn check_shared_history(
        &self,
        revision: u32,
        history: Option<&HistoryState>,
    ) -> Result<(), DeliveryError> {
        // A second target may use the same committed snapshot, never an
        // earlier edit or another branch at the same revision.
        if self.voices.values().any(|voice| {
            voice.requested.revision > revision
                || (voice.requested.revision == revision
                    && voice.requested.history.as_ref() != history)
                || voice
                    .shared_owner_edit
                    .as_ref()
                    .is_some_and(|(edited, state)| {
                        *edited > revision || (*edited == revision && Some(state) != history)
                    })
        }) {
            return Err(DeliveryError::InvalidInput(
                "The shared Orchestra edit is obsolete or belongs to another history.".into(),
            ));
        }
        Ok(())
    }

    fn pin_shared_owner(
        &mut self,
        target: u32,
        revision: u32,
        history: HistoryState,
    ) -> Result<(), DeliveryError> {
        self.check_shared_history(revision, Some(&history))?;
        let voice = self
            .voices
            .get_mut(&target)
            .ok_or(DeliveryError::Unsupported)?;
        if voice.requested.revision >= revision
            || voice
                .shared_owner_edit
                .as_ref()
                .is_some_and(|(last, _)| *last >= revision)
        {
            return Err(DeliveryError::InvalidInput(
                "A newer project revision is required for an owner change.".into(),
            ));
        }
        // Even refused and locally unchanged edits pin their history branch.
        voice.shared_owner_edit = Some((revision, history));
        Ok(())
    }

    fn pin_shared(&mut self, target: u32, next: RequestedBody) -> Result<(), DeliveryError> {
        if !self.voice(target)?.active {
            return Err(DeliveryError::Rejected(
                "Restore the original assignment before applying its code.".into(),
            ));
        }
        self.check_shared_history(next.revision, next.history.as_ref())?;
        self.voices
            .get_mut(&target)
            .ok_or(DeliveryError::Unsupported)?
            .requested
            .pin_shared(next)
    }

    // Drain ordered initialization failures before comparing the final
    // applied revision. A rollback advances the map even though it restores
    // an older sounding request.
    fn reconcile(&mut self, status: Receipt, score: u64) -> Result<Option<Outcome>, EngineError> {
        if !matches!(status.outcome, Outcome::Ready | Outcome::SessionEnded)
            || status.score != score
            || status.mixer != self.mixer
        {
            return Err(unexpected_map());
        }
        let Some(failure) = status.failure else {
            if status.applied != self.revision {
                return Err(unexpected_map());
            }
            self.refused = None;
            return Ok(Some(status.outcome));
        };
        let voice = self
            .voices
            .get_mut(&failure.target)
            .ok_or_else(unexpected_map)?;
        if self.refused == Some((failure.request, failure.target)) {
            // An initialization failure in the claim block never sounded.
            self.refused = None;
        } else {
            if failure.request != voice.sounding.request || failure.request > self.last_request {
                return Err(unexpected_map());
            }
            let revision = self.revision.checked_add(1).ok_or_else(unexpected_map)?;
            voice.sounding = voice.previous.take().ok_or_else(unexpected_map)?;
            self.revision = revision;
            voice.last_rollback = Some(OrchestraRollback {
                request: failure.request,
                target: failure.target,
                frame: failure.frame,
            });
        }
        self.failure_cursor = failure.sequence;
        Ok(None)
    }

    pub(super) fn revision(&self) -> u64 {
        self.revision
    }
}

impl Session {
    fn new(plan: LiveOrchestraPlan) -> Self {
        let target = plan.target();
        let requested = RequestedBody::new(&plan);
        Self::from_startup(plan, 0, BTreeMap::from([(target, Voice::new(requested))]))
    }

    pub(super) fn permits_note_move(&self, revision: u32) -> bool {
        self.voices
            .get(&self.startup.target())
            .is_some_and(|voice| voice.active)
            && self
                .owner_fence
                .as_ref()
                .is_none_or(|last| revision > last.revision)
    }

    // Pin even an idempotent Apply. A later initialization failure can
    // restore a different sounding request without changing the document.
    fn confirm_unchanged(
        &mut self,
        candidate: &LiveOrchestraPlan,
        score: &ScheduledScore,
    ) -> Result<bool, DeliveryError> {
        let revision = candidate.score().revision;
        let voice = self
            .voices
            .get_mut(&self.startup.target())
            .ok_or(DeliveryError::Unsupported)?;
        let unchanged = candidate.source() == voice.sounding.source;
        // An independently published move shares its revision only with the
        // exact pending body it set aside. Startup is already pinned above.
        if (revision == voice.requested.revision && !voice.requested.matches(candidate))
            || (revision == score.revision
                && revision != self.startup.score().revision
                && !candidate.matches_note_move_body(score))
        {
            return Err(DeliveryError::InvalidInput(
                "This project revision already belongs to another edit.".into(),
            ));
        }
        if revision != voice.requested.revision {
            voice.requested = RequestedBody::new(candidate);
        }
        Ok(unchanged)
    }
}

impl Peer<'_> {
    pub(super) fn admit_orchestra(
        &mut self,
        plan: LiveOrchestraPlan,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<Session, EngineError> {
        self.require_initial_orchestra(owner, score, 0, deadline)?;
        Ok(Session::new(plan))
    }

    pub(super) fn admit_shared_orchestra(
        &mut self,
        plan: SharedOrchestraBank,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let clips = self.clips.as_ref().ok_or_else(unexpected_map)?;
        let mixer = self
            .routing
            .as_ref()
            .ok_or_else(unexpected_map)?
            .ingress_epoch();
        self.require_initial_orchestra(clips.owner, clips.wire_revision, mixer, deadline)?;
        let mut voices = BTreeMap::new();
        for voice in plan.voices() {
            if voices
                .insert(voice.target(), Voice::new(RequestedBody::shared(&voice)))
                .is_some()
            {
                return Err(unexpected_map());
            }
        }
        if voices.is_empty() {
            return Err(unexpected_map());
        }
        self.clips.as_mut().ok_or_else(unexpected_map)?.orchestra =
            Some(Session::from_startup(plan, mixer, voices));
        Ok(())
    }

    fn require_initial_orchestra(
        &mut self,
        owner: Owner,
        score: u64,
        mixer: u64,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let status = self.orchestra_status(owner, 0, deadline)?;
        if status.outcome != Outcome::Ready {
            return Err(EngineError::UnsupportedCapability(
                "The native performer could not qualify the live Orchestra layout",
            ));
        }
        if status.applied != 0
            || status.score != score
            || status.mixer != mixer
            || status.failure.is_some()
        {
            return Err(unexpected_map());
        }
        Ok(())
    }

    fn orchestra_status(
        &mut self,
        owner: Owner,
        after: u64,
        deadline: Instant,
    ) -> Result<Receipt, EngineError> {
        let request = orchestra::status(owner, after);
        let first = self.recovery_deadline(deadline);
        let response = self
            .send(Request::OrchestraStatus, &request, first)
            .and_then(|payload| orchestra::receipt(payload, owner, None, Some(after)));
        match response {
            Err(EngineError::Timeout(_)) if self.use_standby() => self
                .send(Request::OrchestraStatus, &request, deadline)
                .and_then(|payload| orchestra::receipt(payload, owner, None, Some(after))),
            result => result,
        }
    }

    fn sync_orchestra<P>(
        &mut self,
        live: &mut Session<P>,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<Outcome, EngineError> {
        loop {
            let status = self.orchestra_status(owner, live.failure_cursor, deadline)?;
            if let Some(outcome) = live.reconcile(status, score)? {
                return Ok(outcome);
            }
        }
    }

    pub(super) fn observe_orchestra_revision<P>(
        &mut self,
        live: &mut Session<P>,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<u64, EngineError> {
        if live.last_request != 0 {
            self.sync_orchestra(live, owner, score, deadline)?;
        }
        Ok(live.revision)
    }

    pub(super) fn observe_orchestra(
        &mut self,
        live: &mut Session,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<OrchestraState, EngineError> {
        self.observe_orchestra_revision(live, owner, score, deadline)?;
        let voice = live
            .voices
            .get(&live.startup.target())
            .ok_or_else(unexpected_map)?;
        Ok(live.state(voice))
    }

    pub(super) fn shared_orchestra_states(
        &mut self,
        deadline: Instant,
    ) -> Result<crate::engine::OrchestraStates, EngineError> {
        let unavailable =
            || EngineError::UnsupportedCapability("This launcher has no live Orchestra");
        let mut clips = self.clips.take().ok_or_else(unavailable)?;
        let result = clips
            .orchestra
            .as_mut()
            .ok_or_else(unavailable)
            .and_then(|live| {
                self.observe_orchestra_revision(live, clips.owner, clips.wire_revision, deadline)?;
                let mut states: Vec<_> = live
                    .voices
                    .iter()
                    .map(|(&owner, voice)| (live.public_target(owner), live.state(voice)))
                    .collect();
                states.sort_unstable_by_key(|row| row.0);
                Ok(states)
            });
        self.clips = Some(clips);
        result
    }

    pub(super) fn replace_shared_orchestra(
        &mut self,
        edit: &SharedOrchestraEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let mut clips = self.clips.take().ok_or(DeliveryError::Unsupported)?;
        let result = (|| {
            if clips.audition_active() {
                return Err(DeliveryError::Rejected(
                    "Wait for the active audition to finish before applying Orchestra changes."
                        .into(),
                ));
            }
            let live = clips.orchestra.as_mut().ok_or(DeliveryError::Unsupported)?;
            let (target, revision) = match edit {
                SharedOrchestraEdit::Body(plan) => (plan.target(), plan.revision()),
                SharedOrchestraEdit::Owner(change) => (change.target(), change.revision()),
                SharedOrchestraEdit::Move(change) => (change.target(), change.revision()),
            };
            let current = || desired.load(Ordering::Acquire) == revision;
            if !current() {
                return Err(DeliveryError::Fenced);
            }
            let startup = live.startup.voice(target).ok_or_else(|| {
                DeliveryError::InvalidInput("Unknown shared Orchestra target.".into())
            })?;
            if !matches!(edit, SharedOrchestraEdit::Move(_)) && live.public_target(target) != target
            {
                return Err(DeliveryError::Rejected("Restore the original instrument number before changing its body or activation.".into()));
            }
            let adoption = match edit {
                SharedOrchestraEdit::Move(change) => {
                    if !self.structural_orchestra {
                        return Err(DeliveryError::Unsupported);
                    }
                    startup
                        .check_move(change)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                    live.check_move(target, change.from(), change.to())?;
                    live.pin_shared_owner(target, revision, change.history_state())?;
                    Adoption::Move(change)
                }
                SharedOrchestraEdit::Body(plan) => {
                    startup
                        .check_replacement(plan)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                    live.pin_shared(target, RequestedBody::shared(plan))?;
                    Adoption::Body(target, plan.source())
                }
                SharedOrchestraEdit::Owner(change) => {
                    if !self.structural_orchestra {
                        return Err(DeliveryError::Unsupported);
                    }
                    startup
                        .check_owner_change(change)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
                    live.pin_shared_owner(target, revision, change.history_state())?;
                    Adoption::Owner(target, change.active(), None)
                }
            };
            let fence = self.orchestra_fence(live, clips.owner, clips.wire_revision, deadline)?;
            if !current() {
                return Err(DeliveryError::Fenced);
            }
            let voice = live.voice(target)?;
            let prepare = match &adoption {
                Adoption::Move(change) => Some(
                    fence
                        .move_owner(target, change.from(), change.to(), &voice.sounding.source)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?,
                ),
                Adoption::Body(_, source) if *source == voice.sounding.source => None,
                Adoption::Body(_, source) => Some(
                    fence
                        .prepare(target, source)
                        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?,
                ),
                Adoption::Owner(_, active, _) => voice
                    .owner_payload(fence, target, *active)
                    .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?,
            };
            let Some(prepare) = prepare else {
                return Ok((OrchestraApplied::Unchanged, voice.sounding.request));
            };
            self.publish_orchestra(live, fence, prepare, adoption, current, deadline)
        })();
        self.clips = Some(clips);
        result
    }

    fn orchestra_fence<P>(
        &mut self,
        live: &mut Session<P>,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<Fence, DeliveryError> {
        let outcome = self
            .sync_orchestra(live, owner, score, deadline)
            .map_err(DeliveryError::Unresolved)?;
        if outcome == Outcome::SessionEnded {
            return Err(DeliveryError::Rejected(
                "The live Orchestra run has ended.".into(),
            ));
        }
        Ok(Fence {
            owner,
            request: live.last_request + 1,
            base: live.revision,
            score,
            mixer: live.mixer,
        })
    }

    pub(super) fn replace_orchestra(
        &mut self,
        edit: OrchestraEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let mut session = self.scheduled.take().ok_or(DeliveryError::Unsupported)?;
        let result = match session.orchestra.take() {
            Some(mut live) => {
                let result = self.apply_orchestra(&mut live, &session, edit, desired, deadline);
                session.orchestra = Some(live);
                result
            }
            None => Err(DeliveryError::Unsupported),
        };
        self.scheduled = Some(session);
        result
    }

    fn apply_orchestra(
        &mut self,
        live: &mut Session,
        session: &super::scheduled::Session,
        edit: OrchestraEdit,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let target = live.startup.target();
        let owner = session.owner;
        let scheduled = &session.score;
        let revision = match &edit {
            OrchestraEdit::Body(plan) => plan.score().revision,
            OrchestraEdit::Owner(change) => change.revision(),
        };
        let current = || desired.load(Ordering::Acquire) == revision;
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        if live
            .owner_fence
            .as_ref()
            .is_some_and(|last| last.rejects(revision, &edit))
            || revision < live.voice(target)?.requested.revision
        {
            return Err(DeliveryError::InvalidInput(
                "The live Orchestra edit is obsolete.".into(),
            ));
        }
        match &edit {
            OrchestraEdit::Body(plan) => {
                if !live.voice(target)?.active {
                    return Err(DeliveryError::Rejected(
                        "Restore the original assignment before applying its code.".into(),
                    ));
                }
                live.startup.check_replacement(plan, scheduled)
            }
            OrchestraEdit::Owner(change) => {
                if !self.structural_orchestra {
                    return Err(DeliveryError::Unsupported);
                }
                if revision <= session.requested
                    || revision <= live.voice(target)?.requested.revision
                {
                    return Err(DeliveryError::InvalidInput(
                        "A newer project revision is required for an owner change.".into(),
                    ));
                }
                live.startup.check_owner_change(change, scheduled)
            }
        }
        .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        let score = wire_revision(scheduled.revision);
        let fence = self.orchestra_fence(live, owner, score, deadline)?;
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        let base_request = live.voice(target)?.sounding.request;
        let prepare = match &edit {
            OrchestraEdit::Body(plan) => {
                if live.confirm_unchanged(plan, scheduled)? {
                    return Ok((OrchestraApplied::Unchanged, base_request));
                }
                fence
                    .prepare(plan.target(), plan.source())
                    .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?
            }
            OrchestraEdit::Owner(change) => {
                // Pin even a locally unchanged restoration or a refused request.
                // A later branch must not silently reuse the same revision.
                let active = live.voice(target)?.active;
                live.owner_fence = Some(OwnerFence {
                    revision,
                    restored: (active && change.active()).then(|| change.history_state()),
                });
                let Some(payload) = live
                    .voice(target)?
                    .owner_payload(fence, target, change.active())
                    .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?
                else {
                    return Ok((OrchestraApplied::Unchanged, base_request));
                };
                payload
            }
        };
        let adoption = match &edit {
            OrchestraEdit::Body(plan) => Adoption::Body(target, plan.source()),
            OrchestraEdit::Owner(change) => Adoption::Owner(
                target,
                change.active(),
                Some(OwnerFence {
                    revision,
                    restored: change.active().then(|| change.history_state()),
                }),
            ),
        };
        self.publish_orchestra(live, fence, prepare, adoption, current, deadline)
    }

    fn publish_orchestra<P>(
        &mut self,
        live: &mut Session<P>,
        fence: Fence,
        prepare: Vec<u8>,
        adoption: Adoption<'_>,
        current: impl Fn() -> bool,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        let target = match adoption {
            Adoption::Move(change) => change.target(),
            Adoption::Body(target, _) | Adoption::Owner(target, ..) => target,
        };
        let base_request = live.voice(target)?.sounding.request;
        live.last_request = fence.request;
        let guard = fence.bytes();
        let mut status = self.orchestra_command(
            Request::OrchestraPrepare,
            &prepare,
            &guard,
            fence,
            &current,
            deadline,
        )?;
        let mut stage = Stage::Preparing;
        while let Some(command) = stage.next(
            status.outcome,
            !current() || Instant::now() + TICK * 8 >= deadline,
        ) {
            match command {
                Request::OrchestraCancel => {
                    stage = Stage::Cancelling {
                        published: stage.published(),
                    }
                }
                Request::OrchestraPublish => stage = Stage::Published,
                Request::OrchestraInspect => thread::sleep(TICK),
                _ => unreachable!("unexpected Orchestra transaction command"),
            }
            match self.orchestra_command(command, &guard, &guard, fence, &current, deadline) {
                Err(DeliveryError::Fenced) if command == Request::OrchestraPublish => {
                    stage = Stage::Withheld;
                }
                reply => status = reply?,
            }
        }
        if status.outcome != Outcome::Applied {
            if status.outcome == Outcome::PreparationFailure && stage.published() {
                live.refused = Some((fence.request, target));
            }
            return Err(orchestra_refusal(status));
        }
        if !stage.published() {
            return Err(DeliveryError::Unresolved(unexpected_map()));
        }
        live.revision = status.applied;
        let voice = live
            .voices
            .get_mut(&target)
            .ok_or_else(|| DeliveryError::Unresolved(unexpected_map()))?;
        let body = matches!(adoption, Adoption::Body(..));
        match adoption {
            Adoption::Move(change) => {
                voice.adopt_owner(fence.request, true);
                live.moved = (change.to() != target).then(|| Box::new(change.clone()));
            }
            Adoption::Body(_, source) => voice.adopt(fence.request, source),
            Adoption::Owner(_, active, scheduled_fence) => {
                voice.adopt_owner(fence.request, active);
                if let Some(fence) = scheduled_fence {
                    live.owner_fence = Some(fence);
                }
            }
        }
        // A recovered Applied receipt can precede a later initialization
        // rollback. Check the map before reporting the confirmed edit.
        self.sync_orchestra(live, fence.owner, fence.score, deadline)
            .map_err(DeliveryError::Unresolved)?;
        if body && live.voice(target)?.sounding.request != fence.request {
            return Err(DeliveryError::Rejected(
                "A note failed initialization. The previous Orchestra body was restored.".into(),
            ));
        }
        Ok((
            OrchestraApplied::Applied {
                request: fence.request,
                revision: status.applied,
                frame: status.frame,
                order: status.order,
            },
            base_request,
        ))
    }

    fn orchestra_command(
        &mut self,
        command: Request,
        payload: &[u8],
        guard: &[u8],
        fence: Fence,
        current: &dyn Fn() -> bool,
        deadline: Instant,
    ) -> Result<Receipt, DeliveryError> {
        let first = self
            .recovery_deadline(deadline)
            .min(Instant::now() + self.deadline);
        // Recheck before every would-block retry, never after acceptance.
        // Cancellation and readback must still run when the draft is stale.
        let can_send = || command != Request::OrchestraPublish || current();
        let response = match self.request_while(command, payload, first, false, &can_send, TICK) {
            Ok(None) => return Err(DeliveryError::Fenced),
            Ok(Some(payload)) => orchestra::receipt(payload, fence.owner, Some(fence), None),
            Err(error) => Err(error),
        };
        let status = match response {
            Ok(status) => Ok(status),
            Err(EngineError::Timeout(_)) if self.use_standby() => {
                let status = self
                    .send(Request::OrchestraInspect, guard, deadline)
                    .and_then(|payload| orchestra::receipt(payload, fence.owner, Some(fence), None))
                    .map_err(DeliveryError::Unresolved)?;
                if matches!(status.outcome, Outcome::Invalid | Outcome::Gap) {
                    return Err(DeliveryError::Unresolved(unexpected_map()));
                }
                Ok(status)
            }
            Err(EngineError::Rejected { message, .. })
                if matches!(command, Request::OrchestraPrepare) =>
            {
                Err(DeliveryError::Rejected(message))
            }
            Err(error) => Err(DeliveryError::Unresolved(error)),
        }?;
        // Once prepared, an unknown token does not prove what happened to
        // the reservation. Cancellation is conclusive only on its Score fence.
        if (!matches!(command, Request::OrchestraPrepare) && status.outcome == Outcome::Invalid)
            || (matches!(status.outcome, Outcome::Cancelled | Outcome::Superseded)
                && status.score != fence.score)
        {
            return Err(DeliveryError::Unresolved(unexpected_map()));
        }
        Ok(status)
    }
}

fn unexpected_map() -> EngineError {
    EngineError::Protocol("unexpected live Orchestra owner, fences or applied revision")
}

fn orchestra_refusal(status: Receipt) -> DeliveryError {
    match status.outcome {
        Outcome::Gap
        | Outcome::Fault
        | Outcome::Applied
        | Outcome::Pending
        | Outcome::Ready
        | Outcome::Submitted => DeliveryError::Unresolved(unexpected_map()),
        Outcome::Cancelled | Outcome::Superseded => DeliveryError::Fenced,
        _ => DeliveryError::Rejected(if status.detail.is_empty() {
            format!(
                "Blue Engine refused live Orchestra replacement ({:?}).",
                status.outcome
            )
        } else {
            status.detail
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(revision: u32, history: HistoryState) -> RequestedBody {
        RequestedBody {
            revision,
            source: "a = p4".into(),
            authored: Some("a = p4 ; draft".into()),
            history: Some(history),
        }
    }

    #[test]
    fn shared_retry_is_pinned_to_the_requested_history_and_authored_body() {
        let mut pinned = request(4, HistoryState::default());
        let owner = HistoryState::default();
        pinned.pin_shared(request(5, owner.clone())).unwrap();
        assert!(pinned.pin_shared(request(4, owner.clone())).is_err());
        assert!(
            pinned
                .pin_shared(request(5, HistoryState::default()))
                .is_err()
        );
        let mut fork = request(5, owner.clone());
        fork.authored = Some("a = p4 ; another draft".into());
        assert!(pinned.pin_shared(fork).is_err());
        pinned.pin_shared(request(5, owner)).unwrap();
    }

    fn sparse_bank() -> Session<()> {
        let history = HistoryState::default();
        Session::from_startup(
            (),
            1,
            [1, 7]
                .into_iter()
                .map(|number| (number, Voice::new(request(4, history.clone()))))
                .collect(),
        )
    }

    #[test]
    fn sparse_targets_share_one_history_fence_but_can_apply_the_same_snapshot() {
        let mut live = sparse_bank();
        let history = HistoryState::default();
        live.pin_shared(7, request(6, history.clone())).unwrap();
        assert!(
            live.pin_shared(1, request(5, HistoryState::default()))
                .is_err()
        );
        assert!(
            live.pin_shared(1, request(6, HistoryState::default()))
                .is_err()
        );
        assert!(live.pin_shared(2, request(6, history.clone())).is_err());
        assert_eq!(live.voices[&1].requested.revision, 4);
        let mut peer = request(6, history);
        peer.source = "a = p6".into();
        live.pin_shared(1, peer).unwrap();
        assert_ne!(
            live.voices[&1].requested.source,
            live.voices[&7].requested.source
        );
    }

    #[test]
    fn moves_reject_an_absent_inactive_or_occupied_owner_before_preparation() {
        let mut live = sparse_bank();
        assert!(live.check_move(1, 1, 8).is_ok());
        assert!(live.check_move(1, 8, 1).is_err());
        assert!(live.check_move(1, 1, 7).is_err());
        assert!(live.check_move(8, 8, 2).is_err());
        live.voices.get_mut(&1).unwrap().adopt_owner(3, false);
        assert!(live.check_move(1, 1, 8).is_err());
        assert_eq!(live.public_target(1), 1);
    }

    #[test]
    fn shared_owner_reactivation_restores_only_the_confirmed_body() {
        let mut live = sparse_bank();
        let peer = live.state(&live.voices[&1]);
        let fence = Fence {
            owner: Owner {
                session: 1,
                generation: 2,
            },
            request: 4,
            base: 3,
            score: 8,
            mixer: 1,
        };
        let voice = live.voices.get_mut(&7).unwrap();
        voice.adopt(1, "confirmed");
        voice.requested.source = "declined".into();
        assert_eq!(
            voice.owner_payload(fence, 7, false).unwrap(),
            Some(fence.change_owner(7, None).unwrap())
        );
        assert!(voice.active);
        voice.adopt_owner(2, false);
        assert!(voice.previous.is_none());
        assert!(voice.owner_payload(fence, 7, false).unwrap().is_none());
        assert_eq!(
            voice.owner_payload(fence, 7, true).unwrap(),
            Some(fence.change_owner(7, Some("confirmed")).unwrap())
        );
        assert!(matches!(
            live.pin_shared(7, request(5, HistoryState::default())),
            Err(DeliveryError::Rejected(_))
        ));
        let inactive = live.state(&live.voices[&7]);
        assert!(!inactive.active);
        assert_eq!((inactive.owner_request, inactive.sounding_request), (2, 1));
        live.voices.get_mut(&7).unwrap().adopt_owner(4, true);
        let restored = live.state(&live.voices[&7]);
        assert!(restored.active);
        assert_eq!((restored.owner_request, restored.sounding_request), (4, 1));
        assert_eq!(live.voices[&7].sounding.source, "confirmed");
        assert_eq!(live.state(&live.voices[&1]), peer);
    }

    #[test]
    fn shared_owner_history_fences_other_targets_and_allows_exact_restored_apply() {
        let mut live = sparse_bank();
        let disabled = HistoryState::default();
        live.pin_shared_owner(7, 6, disabled.clone()).unwrap();
        assert!(live.pin_shared_owner(7, 6, disabled.clone()).is_err());
        assert!(
            live.pin_shared_owner(1, 5, HistoryState::default())
                .is_err()
        );
        assert!(
            live.pin_shared(1, request(6, HistoryState::default()))
                .is_err()
        );
        live.pin_shared(1, request(6, disabled)).unwrap();
        assert!(
            live.pin_shared_owner(7, 5, HistoryState::default())
                .is_err()
        );
        let restored = HistoryState::default();
        live.pin_shared_owner(7, 7, restored.clone()).unwrap();
        assert!(
            live.pin_shared(7, request(7, HistoryState::default()))
                .is_err()
        );
        live.pin_shared(7, request(7, restored)).unwrap();
        assert_eq!(live.voices[&7].sounding.request, 0);
    }

    #[test]
    fn delayed_failure_restores_only_its_own_target_and_advances_the_bank() {
        let mut live = sparse_bank();
        live.voices.get_mut(&7).unwrap().adopt(1, "b");
        live.voices.get_mut(&7).unwrap().adopt(2, "c");
        live.voices.get_mut(&1).unwrap().adopt(3, "d");
        live.last_request = 3;
        live.revision = 3;
        let status = |target, request, sequence| Receipt {
            applied: 4,
            score: 8,
            mixer: 1,
            frame: 256,
            order: 0,
            outcome: Outcome::Ready,
            detail: String::new(),
            failure: Some(orchestra::Failure {
                sequence,
                target,
                frame: 256,
                request,
            }),
        };
        for (target, request) in [(1, 2), (7, 3), (2, 2), (7, 4)] {
            assert!(live.reconcile(status(target, request, 1), 8).is_err());
            assert_eq!(live.failure_cursor, 0);
        }
        assert_eq!(live.reconcile(status(7, 2, 1), 8).unwrap(), None);
        let restored = live.state(&live.voices[&7]);
        let peer = live.state(&live.voices[&1]);
        assert_eq!((restored.revision, peer.revision), (4, 4));
        assert_eq!((restored.sounding_request, peer.sounding_request), (1, 3));
        assert_eq!(live.voices[&7].sounding.source, "b");
        assert_eq!(restored.last_rollback.unwrap().target, 7);
        assert!(peer.last_rollback.is_none());
        live.last_request = 4;
        live.refused = Some((4, 1));
        assert!(live.reconcile(status(7, 4, 2), 8).is_err());
        assert_eq!(live.reconcile(status(1, 4, 2), 8).unwrap(), None);
        assert_eq!(live.state(&live.voices[&1]), peer);
        assert_eq!(live.state(&live.voices[&7]), restored);
    }

    #[test]
    fn shared_rollback_requires_the_refreshed_wire_revision_and_ingress_epoch() {
        let mut live = sparse_bank();
        live.voices.get_mut(&7).unwrap().adopt(2, "a = p5");
        live.revision = 1;
        live.last_request = 2;
        let failure = orchestra::Failure {
            sequence: 1,
            target: 7,
            frame: 128,
            request: 2,
        };
        let status = |score, mixer, failure| Receipt {
            applied: 2,
            score,
            mixer,
            frame: 128,
            order: 0,
            outcome: Outcome::Ready,
            detail: String::new(),
            failure,
        };
        for (score, mixer) in [(5, 1), (8, 0), (8, 3)] {
            assert!(
                live.reconcile(status(score, mixer, Some(failure)), 8)
                    .is_err()
            );
            assert_eq!(live.voices[&7].sounding.request, 2);
            assert_eq!(live.failure_cursor, 0);
        }
        assert!(live.reconcile(status(8, 1, None), 8).is_err());
        assert_eq!(
            live.reconcile(status(8, 1, Some(failure)), 8).unwrap(),
            None
        );
        assert_eq!(
            live.reconcile(status(8, 1, None), 8).unwrap(),
            Some(Outcome::Ready)
        );
        assert_eq!(live.revision(), 2);
        assert_eq!(live.voices[&7].sounding.request, 0);
        assert_eq!(live.voices[&7].last_rollback.unwrap().request, 2);
        assert_eq!(live.failure_cursor, 1);
    }

    #[test]
    fn withheld_publish_releases_the_reservation_even_if_desire_changes_back() {
        for cancelled in [false, true] {
            assert_eq!(
                Stage::Withheld.next(Outcome::Ready, cancelled),
                Some(Request::OrchestraCancel)
            );
            let cancelling = Stage::Cancelling {
                published: Stage::Withheld.published(),
            };
            assert!(!cancelling.published());
            assert_eq!(
                cancelling.next(Outcome::Pending, cancelled),
                Some(Request::OrchestraInspect)
            );
            assert_eq!(cancelling.next(Outcome::Cancelled, cancelled), None);
        }
    }

    #[test]
    fn supersession_cancels_preparation_and_unclaimed_publication() {
        assert!(matches!(
            Stage::Preparing.next(Outcome::Pending, false),
            Some(Request::OrchestraInspect)
        ));
        assert!(matches!(
            Stage::Preparing.next(Outcome::Ready, false),
            Some(Request::OrchestraPublish)
        ));
        for (stage, outcome) in [
            (Stage::Preparing, Outcome::Pending),
            (Stage::Preparing, Outcome::Ready),
            (Stage::Published, Outcome::Submitted),
            (Stage::Published, Outcome::Ready),
        ] {
            assert!(matches!(
                stage.next(outcome, true),
                Some(Request::OrchestraCancel)
            ));
            let cancelling = Stage::Cancelling {
                published: stage.published(),
            };
            assert!(matches!(
                cancelling.next(Outcome::Pending, true),
                Some(Request::OrchestraInspect)
            ));
            assert!(cancelling.next(Outcome::Cancelled, true).is_none());
            assert!(cancelling.next(Outcome::Applied, true).is_none());
            assert_eq!(cancelling.published(), stage.published());
        }
        assert!(matches!(
            Stage::Published.next(Outcome::Ready, false),
            Some(Request::OrchestraCancel)
        ));
    }

    #[test]
    fn assignment_refusal_and_rollback_leave_only_the_exact_explicit_retry() {
        use blue_data::project::{InstrumentEdit, ProjectDocument, ProjectEdit, ProjectOperation};
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../fixtures/scheduled-piano-roll.blue"),
                "study.blue",
                "project"
            )
            .ok
        );
        let plan = doc.prepare_live_orchestra().unwrap();
        let edit = |suffix: &str| {
            let mut doc = doc.clone();
            let patch = doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(InstrumentEdit {
                        target: plan.owner().to_opaque_id(),
                        text: plan.authored_body().replace(", p4", suffix),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
            doc.prepare_live_orchestra().unwrap()
        };
        let mut live = Session::new(plan.clone());
        let score = plan.score();
        let b = edit(", p4 + 10");
        let comment = edit(", p4 + 10 ; fork");
        let c = edit(", p4 + 20");
        assert_eq!(b.source(), comment.source());
        assert_ne!(b.authored_body(), comment.authored_body());
        assert!(!live.confirm_unchanged(&b, score).unwrap());
        // A refusal never replaces the sounding version.
        assert!(live.confirm_unchanged(&comment, score).is_err());
        assert!(live.confirm_unchanged(&c, score).is_err());
        assert!(!live.confirm_unchanged(&b, score).unwrap());
        let startup = std::mem::replace(
            &mut live.voices.get_mut(&plan.target()).unwrap().sounding,
            Version {
                source: b.source().into(),
                request: 2,
            },
        );
        assert!(live.confirm_unchanged(&b, score).unwrap());
        // A delayed initialization rollback cannot release the revision.
        live.voices.get_mut(&plan.target()).unwrap().sounding = startup;
        assert!(live.confirm_unchanged(&comment, score).is_err());
        assert!(!live.confirm_unchanged(&b, score).unwrap());
    }

    #[test]
    fn track_apply_unchanged_then_rollback_preserves_only_the_same_retry() {
        use blue_data::project::{InstrumentEdit, ProjectDocument, ProjectEdit, ProjectOperation};
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../fixtures/scheduled-track-piano.blue"),
                "study.blue",
                "project"
            )
            .ok
        );
        let plan = doc.prepare_live_orchestra().unwrap();
        let mut live = super::Session::new(plan.clone());
        let edit = |mut doc: ProjectDocument, shift: &str| {
            let instrument = InstrumentEdit {
                target: plan.track_owner().unwrap().0.into(),
                text: plan.authored_body().replace(", p4", shift),
                ..Default::default()
            };
            let patch = doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(instrument),
                    ..Default::default()
                },
            );
            doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
            doc.prepare_live_orchestra().unwrap()
        };
        let b = edit(doc.clone(), ", p4 + 10");
        let c = edit(doc.clone(), ", p4 + 20");
        let a = edit(doc, ", p4  ");
        assert!(!live.confirm_unchanged(&b, plan.score()).unwrap());
        let startup = std::mem::replace(
            &mut live.voices.get_mut(&plan.target()).unwrap().sounding,
            super::Version {
                source: b.source().into(),
                request: 1,
            },
        );
        assert!(live.confirm_unchanged(&b, plan.score()).unwrap());
        live.voices.get_mut(&plan.target()).unwrap().sounding = startup;
        assert!(live.confirm_unchanged(&c, plan.score()).is_err());
        assert!(live.confirm_unchanged(&a, plan.score()).is_err());
        assert!(!live.confirm_unchanged(&b, plan.score()).unwrap());
    }
}
