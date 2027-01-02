//! One explicit editor request per scheduled Track pass. A document
//! revision identifies content, but retrying that content needs a fresh
//! cancellation token. Only the scheduled worker can adopt a candidate.
use super::*;
use crate::engine::{MachineApplyStatus as Status, Player};
use std::sync::atomic::AtomicU32;

#[derive(Default)]
pub(super) struct Track {
    queued: Option<Box<ProjectDocument>>,
    desired: Option<Arc<AtomicU32>>,
    receipt: Option<(u32, Status)>,
    confirmed: Option<u64>,
    // Engine request, raw body. Keep one prior version for init rollback.
    sounding: Option<(u64, String)>,
    prior: Option<(u64, String)>,
}

impl State {
    fn track_matches(&self, doc: &ProjectDocument, track: &str) -> bool {
        self.active
            && self.document == doc.document_id()
            && self.observed == doc.revision()
            && self.observed_state.as_ref() == Some(&doc.history_state())
            && self
                .plan
                .as_ref()
                .and_then(|p| p.track_owner())
                .is_some_and(|(id, mark)| {
                    track == id && mark == doc.track_instrument_revision(track)
                })
    }

    fn sounding_track_body(&self) -> Option<&str> {
        self.track
            .sounding
            .as_ref()
            .map(|(_, s)| s.as_str())
            .or_else(|| self.plan.as_ref().map(|p| p.authored_body()))
    }

    pub(super) fn cancel_track(&mut self) {
        self.track.queued = None;
        if let Some(token) = self.track.desired.take() {
            token.fetch_xor(u32::MAX, Ordering::Release);
        }
        self.track.receipt = None;
        self.track.confirmed = None;
    }

    // A rollback may have happened between observing the clock and
    // processing an Apply. Reconcile the host's actual voice first, even
    // for an idempotent request or a reply to a now-closed editor.
    pub(super) fn reconcile_track(&mut self, request: u64) -> Result<(), String> {
        if self.track.sounding.as_ref().map_or(0, |v| v.0) == request {
            return Ok(());
        }
        let restored = self.track.prior.take();
        if restored.as_ref().map_or(0, |v| v.0) != request {
            return Err("Lost the sounding Track instrument. Play again.".into());
        }
        self.track.sounding = restored;
        if self.track.confirmed.take().is_some_and(|id| id != request)
            && let Some((_, status @ Status::Applied)) = self.track.receipt.as_mut()
        {
            *status = Status::Failed(
                "Initialization failed. The previous Track instrument is still playing.".into(),
            );
        }
        Ok(())
    }

    fn complete_track(
        &mut self,
        token: &Arc<AtomicU32>,
        body: String,
        result: Result<(OrchestraApplied, u64), DeliveryError>,
        log: &Log,
    ) -> Result<(), String> {
        let current = self
            .track
            .desired
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, token));
        // Even an abandoned request can win a race with audio adoption.
        // Reconcile what sounds without sending a receipt to a new frame.
        if let Ok((receipt, base)) = result {
            self.reconcile_track(base)?;
            let request = match receipt {
                OrchestraApplied::Applied { request, .. } => {
                    self.track.prior = self.track.sounding.replace((request, body));
                    request
                }
                OrchestraApplied::Unchanged => {
                    self.track.sounding = Some((base, body));
                    base
                }
            };
            if current {
                self.track.confirmed = Some(request);
            }
        }
        if let Err(DeliveryError::Unresolved(error)) = &result {
            return Err(format!(
                "Track publication could not be confirmed. Play again. {error}"
            ));
        }
        if current {
            self.track.desired = None;
            let status = match result {
                Ok(_) => {
                    notice(log, "Track body confirmed for subsequent notes.".into());
                    Status::Applied
                }
                Err(e) => {
                    let text = format!(
                        "Could not apply Track instrument. The previous body continues. {e}"
                    );
                    capture(format!("\n{text}\n").as_bytes(), log.clone());
                    Status::Failed(text)
                }
            };
            self.track.receipt = Some((self.observed, status));
        }
        Ok(())
    }
}

impl Schedule {
    pub(super) fn publish_track(
        &self,
        session: &mut EngineSession,
        cancelled: &AtomicBool,
        reporting: &Reporting<'_>,
    ) -> Result<bool, String> {
        let (doc, token, metering) = {
            let mut state = self.lock()?;
            let Some(doc) = state.track.queued.take() else {
                return Ok(false);
            };
            let Some(token) = state.track.desired.clone() else {
                return Ok(false);
            };
            (doc, token, state.metering)
        };
        let prepared = doc.prepare_live_orchestra_with(metering);
        if cancelled.load(Ordering::Acquire) || token.load(Ordering::Acquire) != doc.revision() {
            return Ok(true);
        }
        self.check_health()?;
        reporting.check_health()?;
        let mut body = String::new();
        let result = prepared
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|candidate| {
                body = candidate.authored_body().to_owned();
                session.replace_orchestra_with_base(candidate, token.clone())
            });
        self.lock()?
            .complete_track(&token, body, result, reporting.log)?;
        Ok(true)
    }
}

impl Player {
    fn track_schedule(&self) -> Option<&Schedule> {
        self.publication_run()?.schedule.as_ref()
    }
    pub(crate) fn track_apply_run(&self) -> Option<Arc<AtomicBool>> {
        let run = self.publication_run()?;
        let state = run.schedule.as_ref()?.lock().ok()?;
        state.plan.as_ref()?.track_owner()?;
        state.active.then(|| run.token())
    }
    #[cfg(test)]
    pub(crate) fn track_apply_status(&self, doc: &ProjectDocument, track: &str) -> Status {
        let Some(body) = doc.track_instrument_target(track).and_then(|t| t.text) else {
            return Status::Unavailable;
        };
        self.track_draft_status(doc, track, &body, &body).0
    }

    /// The badge describes the visible body. The busy flag belongs to the
    /// request and must still block a second Apply after more typing.
    pub(crate) fn track_draft_status(
        &self,
        doc: &ProjectDocument,
        track: &str,
        committed: &str,
        visible: &str,
    ) -> (Status, bool) {
        let unavailable = (Status::Unavailable, false);
        let Some(run) = self.publication_run() else {
            return unavailable;
        };
        let Some(schedule) = &run.schedule else {
            return unavailable;
        };
        let Ok(state) = schedule.lock() else {
            return unavailable;
        };
        if state.fallback || !state.track_matches(doc, track) {
            return unavailable;
        }
        let busy = state.track.desired.is_some();
        let receipt = state
            .track
            .receipt
            .as_ref()
            .filter(|(revision, _)| visible == committed && *revision == doc.revision())
            .map(|(_, status)| status);
        // A cancelled request can still land before its retry is rejected.
        // Only the actual sounding version determines whether to offer Apply.
        let status = if state.sounding_track_body() == Some(visible) {
            if matches!(receipt, Some(Status::Applied)) {
                Status::Applied
            } else {
                Status::Current
            }
        } else if busy && visible == committed {
            Status::Applying
        } else if let Some(Status::Failed(reason)) = receipt {
            Status::Failed(reason.clone())
        } else {
            Status::Pending
        };
        (status, busy)
    }

    pub(crate) fn apply_track_body(&mut self, doc: &ProjectDocument, track: &str) {
        let Some(schedule) = self.track_schedule() else {
            return;
        };
        let Ok(mut state) = schedule.lock() else {
            return;
        };
        if state.fallback
            || !state.track_matches(doc, track)
            || state.track.desired.is_some()
            || doc
                .track_instrument_target(track)
                .and_then(|t| t.text)
                .is_none_or(|body| state.sounding_track_body() == Some(body.as_str()))
        {
            return;
        }
        state.track.receipt = None;
        state.track.confirmed = None;
        state.track.desired = Some(Arc::new(AtomicU32::new(doc.revision())));
        state.track.queued = Some(Box::new(doc.clone()));
    }
    pub(crate) fn cancel_track_apply(&mut self, track: &str) {
        if let Some(schedule) = self.server.as_ref().and_then(|r| r.schedule.as_ref()) {
            let Ok(mut state) = schedule.lock() else {
                return;
            };
            if state
                .plan
                .as_ref()
                .and_then(|p| p.track_owner())
                .is_some_and(|(id, _)| id == track)
            {
                state.cancel_track();
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn test_track_token(&self) -> Arc<AtomicU32> {
        self.track_schedule()
            .unwrap()
            .lock()
            .unwrap()
            .track
            .desired
            .clone()
            .unwrap()
    }

    #[cfg(test)]
    pub(crate) fn confirm_test_track_apply(&self) {
        let mut state = self.track_schedule().unwrap().lock().unwrap();
        let token = state.track.desired.clone().unwrap();
        let doc = state.track.queued.take().unwrap();
        let plan = doc.prepare_live_orchestra().unwrap();
        let base = state.track.sounding.as_ref().map_or(0, |(id, _)| *id);
        let applied = OrchestraApplied::Applied {
            request: base + 1,
            revision: u64::from(doc.revision()),
            frame: 42,
            order: 0,
        };
        state
            .complete_track(
                &token,
                plan.authored_body().into(),
                Ok((applied, base)),
                &self.log,
            )
            .unwrap();
    }

    #[cfg(test)]
    pub(crate) fn rollback_test_track_apply(&self) {
        self.track_schedule()
            .unwrap()
            .lock()
            .unwrap()
            .reconcile_track(0)
            .unwrap();
    }

    #[cfg(test)]
    pub(crate) fn reject_test_track_apply(&self, token: &Arc<AtomicU32>, reason: &str) {
        let mut state = self.track_schedule().unwrap().lock().unwrap();
        if state
            .track
            .desired
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, token))
        {
            state.track.queued = None;
        }
        state
            .complete_track(
                token,
                String::new(),
                Err(DeliveryError::Rejected(reason.into())),
                &self.log,
            )
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheduled() -> (Player, ProjectDocument, String) {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../../rust/fixtures/scheduled-track-piano.blue"),
                "track.blue",
                "study"
            )
            .ok
        );
        let track = doc.score_layer_targets()[0].id.clone();
        let mut player = Player::default();
        player.install_test_schedule(&doc, true);
        assert_eq!(player.track_apply_status(&doc, &track), Status::Current);
        (player, doc, track)
    }

    fn edit(branch: &mut ProjectDocument, track: &str, text: &str) {
        use blue_data::project::{InstrumentEdit, ProjectEdit, ProjectOperation};
        let patch = branch.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: track.to_owned(),
                    text: text.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        branch
            .submit(ProjectOperation::Text(patch))
            .unwrap()
            .unwrap();
    }

    fn changed() -> (Player, ProjectDocument, String) {
        let (player, mut doc, track) = scheduled();
        edit(&mut doc, &track, "outs 0, 0");
        player
            .track_schedule()
            .unwrap()
            .catch_up(&doc, LiveEdit::Orchestra);
        (player, doc, track)
    }

    #[test]
    fn track_apply_late_success_outweighs_a_failed_retry_of_the_same_body() {
        let (mut player, doc, track) = changed();
        let schedule = player.track_schedule().unwrap().clone();
        player.apply_track_body(&doc, &track);
        let old = player.test_track_token();
        schedule.lock().unwrap().track.queued.take().unwrap();
        player.cancel_track_apply(&track);
        player.apply_track_body(&doc, &track);
        let retry = player.test_track_token();
        let receipt = OrchestraApplied::Applied {
            request: 1,
            revision: 1,
            frame: 42,
            order: 0,
        };
        schedule
            .lock()
            .unwrap()
            .complete_track(&old, "outs 0, 0".into(), Ok((receipt, 0)), &player.log)
            .unwrap();
        player.reject_test_track_apply(&retry, "rejected retry");
        assert_eq!(player.track_apply_status(&doc, &track), Status::Current);
        player.apply_track_body(&doc, &track);
        assert!(schedule.lock().unwrap().track.desired.is_none());
    }

    #[test]
    fn track_apply_stop_revokes_queued_and_in_flight_tokens() {
        for taken in [false, true] {
            let (mut player, doc, track) = changed();
            let schedule = player.track_schedule().unwrap().clone();
            player.apply_track_body(&doc, &track);
            let token = player.test_track_token();
            if taken {
                assert!(schedule.lock().unwrap().track.queued.take().is_some());
            }
            assert_eq!(token.load(Ordering::Acquire), doc.revision());
            player.stop();
            assert_ne!(token.load(Ordering::Acquire), doc.revision());
            let state = schedule.lock().unwrap();
            assert!(state.track.desired.is_none() && state.track.queued.is_none());
        }
    }

    #[test]
    fn track_apply_declined_schedule_never_confirms_a_body() {
        let (mut player, doc, track) = scheduled();
        let schedule = Schedule::new(
            doc.document_id(),
            doc.revision(),
            false,
            Some(doc.prepare_live_orchestra().unwrap()),
        );
        player.server.as_mut().unwrap().schedule = Some(schedule.clone());
        assert_eq!(player.track_apply_status(&doc, &track), Status::Unavailable);
        schedule.fallback_to_prepared().unwrap();
        assert_eq!(player.track_apply_status(&doc, &track), Status::Unavailable);
        assert!(player.track_apply_run().is_none());
        player.stop();
        assert_eq!(player.track_apply_status(&doc, &track), Status::Unavailable);
    }

    #[test]
    fn track_apply_rejects_a_finished_worker_before_polling() {
        let (mut player, doc, track) = scheduled();
        let schedule = player.track_schedule().unwrap().clone();
        let worker = thread::spawn(|| Ok(()));
        while !worker.is_finished() {
            thread::yield_now();
        }
        player.server.as_mut().unwrap().worker = Some(worker);
        assert!(player.track_apply_run().is_none());
        assert_eq!(player.track_apply_status(&doc, &track), Status::Unavailable);
        player.apply_track_body(&doc, &track);
        assert!(schedule.lock().unwrap().track.desired.is_none());
        player.server.as_mut().unwrap().schedule = None;
        assert!(player.publication_run().is_none());
        assert_eq!(player.track_apply_status(&doc, &track), Status::Unavailable);
    }

    #[test]
    fn track_apply_cannot_follow_a_history_fork_at_the_same_revision() {
        let (mut player, mut doc, track) = scheduled();
        let mut fork = doc.clone();
        for (branch, text) in [(&mut doc, "outs 0, 0"), (&mut fork, "outs 1, 1")] {
            edit(branch, &track, text);
        }
        let schedule = player.track_schedule().unwrap().clone();
        schedule.catch_up(&doc, LiveEdit::Orchestra);
        assert_eq!(doc.revision(), fork.revision());
        assert_eq!(player.track_apply_status(&doc, &track), Status::Pending);
        player.apply_track_body(&fork, &track);
        assert!(schedule.lock().unwrap().track.desired.is_none());
        player.apply_track_body(&doc, &track);
        assert_eq!(player.track_apply_status(&doc, &track), Status::Applying);
        assert_eq!(
            player.track_apply_status(&fork, &track),
            Status::Unavailable
        );
    }

    fn publish(state: &mut State, base: u64, request: u64, body: &str) {
        let token = Arc::new(AtomicU32::new(state.observed));
        state.track.desired = Some(token.clone());
        let receipt = if request == base {
            OrchestraApplied::Unchanged
        } else {
            OrchestraApplied::Applied {
                request,
                revision: request,
                frame: 42,
                order: 0,
            }
        };
        state
            .complete_track(&token, body.into(), Ok((receipt, base)), &Log::default())
            .unwrap();
    }

    #[test]
    fn cancelled_track_receipt_cannot_hide_uncertain_delivery_or_complete_a_retry() {
        let mut state = State::default();
        let old = Arc::new(AtomicU32::new(state.observed));
        state.track.desired = Some(old.clone());
        state.cancel_track();
        let retry = Arc::new(AtomicU32::new(state.observed));
        state.track.desired = Some(retry.clone());
        let error = state
            .complete_track(
                &old,
                String::new(),
                Err(DeliveryError::Unresolved(EngineError::Timeout("apply"))),
                &Log::default(),
            )
            .unwrap_err();
        assert!(error.contains("could not be confirmed"));
        assert!(state.track.receipt.is_none());
        assert!(Arc::ptr_eq(state.track.desired.as_ref().unwrap(), &retry));
    }

    #[test]
    fn track_apply_reconciles_rollback_between_clock_and_apply() {
        let mut state = State::default();
        publish(&mut state, 0, 1, "A");
        publish(&mut state, 1, 2, "B");
        // B failed unseen and undo is an idempotent Apply of A.
        publish(&mut state, 1, 1, "A ");
        state.reconcile_track(1).unwrap();
        assert_eq!(state.track.receipt, Some((0, Status::Applied)));
        assert_eq!(state.track.sounding, Some((1, "A ".into())));
        publish(&mut state, 1, 3, "B");
        // B failed again before C was published, then C failed as well.
        publish(&mut state, 1, 4, "C");
        state.reconcile_track(1).unwrap();
        assert_eq!(state.track.sounding, Some((1, "A ".into())));
        assert!(matches!(state.track.receipt, Some((_, Status::Failed(_)))));
    }

    #[test]
    fn track_apply_repeated_receipt_belongs_to_the_same_sounding_request() {
        let mut state = State::default();
        publish(&mut state, 0, 1, "B");
        publish(&mut state, 1, 1, "B");
        state.reconcile_track(0).unwrap();
        assert!(matches!(state.track.receipt, Some((_, Status::Failed(_)))));
        publish(&mut state, 0, 2, "B");
        assert_eq!(state.track.receipt, Some((0, Status::Applied)));
        assert_eq!(state.track.sounding, Some((2, "B".into())));
    }
}
