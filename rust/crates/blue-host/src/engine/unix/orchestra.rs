//! The same worker that owns the scheduled run serializes live source work.
//! Csound compilation and adoption stay in the native engine. Rust publishes
//! only after preparation and updates the sounding version from receipts.
use super::{EngineError, Peer, Request, TICK, scheduled::wire_revision};
use crate::engine::{
    DeliveryError, OrchestraApplied, OrchestraRollback, OrchestraState,
    shared::wire::{
        Owner,
        orchestra::{self, Fence, Outcome, Receipt},
    },
};
use blue_data::project::{LiveOrchestraPlan, ScheduledScore};
use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Instant,
};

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
}

impl RequestedBody {
    fn new(plan: &LiveOrchestraPlan) -> Self {
        Self {
            revision: plan.score().revision,
            source: plan.source().into(),
            authored: plan
                .track_owner()
                .is_none()
                .then(|| plan.authored_body().into()),
        }
    }

    fn matches(&self, candidate: &LiveOrchestraPlan) -> bool {
        self.source == candidate.source()
            && self
                .authored
                .as_deref()
                .is_none_or(|text| text == candidate.authored_body())
    }
}

pub(super) struct Session {
    startup: LiveOrchestraPlan,
    sounding: Version,
    previous: Option<Version>,
    last_request: u64,
    requested: RequestedBody,
    revision: u64,
    failure_cursor: u64,
    last_rollback: Option<OrchestraRollback>,
}

#[derive(Clone, Copy)]
enum Stage {
    Preparing,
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

impl Session {
    fn new(plan: LiveOrchestraPlan) -> Self {
        Self {
            sounding: Version {
                source: plan.source().into(),
                request: 0,
            },
            requested: RequestedBody::new(&plan),
            startup: plan,
            previous: None,
            last_request: 0,
            revision: 0,
            failure_cursor: 0,
            last_rollback: None,
        }
    }

    // Pin even an idempotent Apply. A later initialization failure can
    // restore a different sounding request without changing the document.
    fn confirm_unchanged(
        &mut self,
        candidate: &LiveOrchestraPlan,
        score: &ScheduledScore,
    ) -> Result<bool, DeliveryError> {
        let revision = candidate.score().revision;
        let unchanged = candidate.source() == self.sounding.source;
        // An independently published move shares its revision only with the
        // exact pending body it set aside. Startup is already pinned above.
        if (revision == self.requested.revision && !self.requested.matches(candidate))
            || (revision == score.revision
                && revision != self.startup.score().revision
                && !candidate.matches_note_move_body(score))
        {
            return Err(DeliveryError::InvalidInput(
                "This project revision already belongs to another edit.".into(),
            ));
        }
        if revision != self.requested.revision {
            self.requested = RequestedBody::new(candidate);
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
        let status = self.orchestra_status(owner, 0, deadline)?;
        if status.outcome != Outcome::Ready {
            return Err(EngineError::UnsupportedCapability(
                "The native performer could not qualify the live Orchestra layout",
            ));
        }
        if status.applied != 0 || status.score != score || status.failure.is_some() {
            return Err(unexpected_map());
        }
        Ok(Session::new(plan))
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

    fn sync_orchestra(
        &mut self,
        live: &mut Session,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<Outcome, EngineError> {
        loop {
            let status = self.orchestra_status(owner, live.failure_cursor, deadline)?;
            if !matches!(status.outcome, Outcome::Ready | Outcome::SessionEnded)
                || status.score != score
            {
                return Err(unexpected_map());
            }
            let Some(failure) = status.failure else {
                if status.applied != live.revision {
                    return Err(unexpected_map());
                }
                return Ok(status.outcome);
            };
            if failure.target != live.startup.target() || failure.request > live.last_request {
                return Err(unexpected_map());
            }
            if failure.request == live.sounding.request {
                live.sounding = live.previous.take().ok_or_else(unexpected_map)?;
                live.revision = live.revision.checked_add(1).ok_or_else(unexpected_map)?;
                live.last_rollback = Some(OrchestraRollback {
                    request: failure.request,
                    target: failure.target,
                    frame: failure.frame,
                });
            }
            // Preparation refusals in their claim block are recorded too.
            // Their token was never accepted as the sounding request.
            live.failure_cursor = failure.sequence;
        }
    }

    pub(super) fn observe_orchestra(
        &mut self,
        live: &mut Session,
        owner: Owner,
        score: u64,
        deadline: Instant,
    ) -> Result<OrchestraState, EngineError> {
        if live.last_request != 0 {
            self.sync_orchestra(live, owner, score, deadline)?;
        }
        Ok(OrchestraState {
            revision: live.revision,
            sounding_request: live.sounding.request,
            last_rollback: live.last_rollback,
        })
    }

    pub(super) fn replace_orchestra(
        &mut self,
        candidate: LiveOrchestraPlan,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let mut session = self.scheduled.take().ok_or(DeliveryError::Unsupported)?;
        let result = match session.orchestra.as_mut() {
            Some(live) => self.apply_orchestra(
                live,
                session.owner,
                &session.score,
                candidate,
                desired,
                deadline,
            ),
            None => Err(DeliveryError::Unsupported),
        };
        self.scheduled = Some(session);
        result
    }

    fn apply_orchestra(
        &mut self,
        live: &mut Session,
        owner: Owner,
        scheduled: &ScheduledScore,
        candidate: LiveOrchestraPlan,
        desired: &AtomicU32,
        deadline: Instant,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let revision = candidate.score().revision;
        let current = || desired.load(Ordering::Acquire) == revision;
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        live.startup
            .check_replacement(&candidate, scheduled)
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        if revision < live.requested.revision {
            return Err(DeliveryError::InvalidInput(
                "The live Orchestra edit is obsolete.".into(),
            ));
        }
        let score = wire_revision(scheduled.revision);
        let outcome = self
            .sync_orchestra(live, owner, score, deadline)
            .map_err(DeliveryError::Unresolved)?;
        if outcome == Outcome::SessionEnded {
            return Err(DeliveryError::Rejected(
                "The live Orchestra run has ended.".into(),
            ));
        }
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        let base_request = live.sounding.request;
        if live.confirm_unchanged(&candidate, scheduled)? {
            return Ok((OrchestraApplied::Unchanged, base_request));
        }
        let fence = Fence {
            owner,
            request: live.last_request + 1,
            base: live.revision,
            score,
        };
        let prepare = fence
            .prepare(candidate.target(), candidate.source())
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))?;
        if !current() {
            return Err(DeliveryError::Fenced);
        }
        live.last_request = fence.request;
        let guard = fence.bytes();
        let mut status =
            self.orchestra_command(Request::OrchestraPrepare, &prepare, &guard, fence, deadline)?;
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
            status = self.orchestra_command(command, &guard, &guard, fence, deadline)?;
        }
        if status.outcome != Outcome::Applied {
            return Err(orchestra_refusal(status));
        }
        if !stage.published() {
            return Err(DeliveryError::Unresolved(unexpected_map()));
        }
        live.revision = status.applied;
        live.previous = Some(std::mem::replace(
            &mut live.sounding,
            Version {
                source: candidate.source().into(),
                request: fence.request,
            },
        ));
        // A recovered Applied receipt can precede a later initialization
        // rollback. Check the map before reporting the confirmed edit.
        self.sync_orchestra(live, owner, score, deadline)
            .map_err(DeliveryError::Unresolved)?;
        if live.sounding.request != fence.request {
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
        deadline: Instant,
    ) -> Result<Receipt, DeliveryError> {
        let first = self.recovery_deadline(deadline);
        let response = self
            .send(command, payload, first)
            .and_then(|payload| orchestra::receipt(payload, fence.owner, Some(fence), None));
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
            &mut live.sounding,
            Version {
                source: b.source().into(),
                request: 2,
            },
        );
        assert!(live.confirm_unchanged(&b, score).unwrap());
        // A delayed initialization rollback cannot release the revision.
        live.sounding = startup;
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
            &mut live.sounding,
            super::Version {
                source: b.source().into(),
                request: 1,
            },
        );
        assert!(live.confirm_unchanged(&b, plan.score()).unwrap());
        live.sounding = startup;
        assert!(live.confirm_unchanged(&c, plan.score()).is_err());
        assert!(live.confirm_unchanged(&a, plan.score()).is_err());
        assert!(!live.confirm_unchanged(&b, plan.score()).unwrap());
    }
}
