//! Structural assignment edits share the scheduled FIFO, never the body request.
//! Only an observed edge on the admitted row can enqueue an ownership change.
use super::*;
use std::sync::atomic::AtomicU32;

pub(super) struct Owner {
    observed: Option<bool>,
    // Preserve only a pending edge fenced by a temporary layout change.
    // Keep the original token until a possible late receipt is settled.
    interrupted: Option<(bool, Arc<AtomicU32>)>,
    pub(super) pending: Option<Arc<AtomicU32>>,
    pub(super) retired: bool,
    pub(super) request: u64,
}

impl Default for Owner {
    fn default() -> Self {
        Self {
            observed: Some(true),
            interrupted: None,
            pending: None,
            retired: false,
            request: 0,
        }
    }
}

impl State {
    pub(super) fn cancel_owner(&mut self) {
        self.owner.interrupted = None;
        if let Some(token) = self.owner.pending.take() {
            token.fetch_xor(u32::MAX, Ordering::Release);
            self.pending.retain(|(kind, _)| *kind != LiveEdit::Compiled);
        }
    }

    pub(super) fn observe_owner(&mut self, doc: &ProjectDocument) {
        let active = self.plan.as_ref().and_then(|p| p.owner_enabled(doc));
        let contiguous = self.observed.checked_add(1) == Some(doc.revision());
        if !contiguous {
            self.owner.interrupted = None;
        }
        if active != self.owner.observed {
            let interrupted = if active.is_none() && contiguous {
                // Only one publication can be on the wire. If this is a
                // second interruption before dispatch, retain its predecessor.
                let queued = self
                    .pending
                    .iter()
                    .any(|(kind, _)| *kind == LiveEdit::Compiled);
                let previous = self.owner.observed.zip(self.owner.pending.clone());
                if queued {
                    self.owner.interrupted.take().or(previous)
                } else {
                    previous
                }
            } else {
                None
            };
            self.cancel_owner();
            self.owner.interrupted = interrupted;
            self.owner.observed = active;
        }
    }

    fn queue_owner(&mut self, doc: &ProjectDocument) -> bool {
        if !self.active
            || !self.orchestra
            || self.fallback
            || self.document != doc.document_id()
            || self.observed.checked_add(1) != Some(doc.revision())
        {
            return false;
        }
        let Some(active) = self.plan.as_ref().and_then(|p| p.owner_enabled(doc)) else {
            return false;
        };
        let interrupted = if self.owner.observed.is_none() {
            self.owner.interrupted.take()
        } else {
            None
        };
        if self.owner.observed != Some(!active) && interrupted.is_none() {
            return false;
        }
        // Fence a superseded request even if the worker has already popped
        // it. Undo must still publish: the previous request may have landed.
        self.cancel_owner();
        if self.pending.len() >= 8 {
            return false;
        }
        self.observe_assignment(doc, LiveEdit::Compiled);
        // A different desired state is a genuine new edge. A late refusal
        // can only settle the original intent, never its opposite.
        self.owner.interrupted = interrupted.filter(|(desired, _)| *desired == active);
        self.observed = doc.revision();
        self.owner.pending = Some(Arc::new(AtomicU32::new(doc.revision())));
        self.pending.push_back((LiveEdit::Compiled, doc.clone()));
        true
    }

    fn finish_owner(
        &mut self,
        token: &Arc<AtomicU32>,
        revision: u32,
        active: bool,
        result: Result<(OrchestraApplied, u64), DeliveryError>,
        log: &Log,
    ) -> Result<(), String> {
        let current = self
            .owner
            .pending
            .as_ref()
            .is_some_and(|pending| Arc::ptr_eq(pending, token));
        let interrupted = self
            .owner
            .interrupted
            .as_ref()
            .is_some_and(|(_, prior)| Arc::ptr_eq(prior, token));
        if current {
            self.owner.pending = None;
            self.owner.interrupted = None;
        }
        match result {
            Ok((receipt, sounding)) => {
                // An earlier request may have crossed the wire before Undo.
                // Its receipt is authoritative, but cannot clear a newer job.
                self.assignment.reconcile(sounding)?;
                match receipt {
                    OrchestraApplied::Applied { request, .. } => self.owner.request = request,
                    OrchestraApplied::Unchanged if self.owner.retired == active => {
                        return Err("Unexpected Orchestra assignment state. Play again.".into());
                    }
                    OrchestraApplied::Unchanged => {}
                }
                self.owner.retired = !active;
                if current {
                    let status = if active { "restored" } else { "retired" };
                    let detail = match receipt {
                        OrchestraApplied::Unchanged => "already confirmed".to_owned(),
                        OrchestraApplied::Applied { frame, .. } => format!("at frame {frame}"),
                    };
                    notice(
                        log,
                        format!(
                            "Orchestra project revision {revision} · assignment {status} ({detail}) for subsequent notes."
                        ),
                    );
                }
            }
            Err(DeliveryError::Unresolved(error)) => {
                self.active = false;
                return Err(format!(
                    "Orchestra assignment change could not be confirmed. Play again. {error}"
                ));
            }
            Err(DeliveryError::Fenced) if !current => {}
            Err(error) if current || interrupted => {
                // Do not retry a conclusive refusal just because the same
                // pending intent regained a compatible snapshot.
                self.cancel_owner();
                self.orchestra_failure(log, format!("Orchestra project revision {revision}: assignment change could not apply. Play again to hear the edit. {error}"));
            }
            Err(_) => {}
        }
        Ok(())
    }
}

impl crate::engine::Player {
    pub(in crate::engine) fn queue_owner_change(&self, doc: &ProjectDocument) -> bool {
        self.publication_run()
            .and_then(|run| run.schedule.as_ref())
            .is_some_and(|schedule| {
                schedule
                    .lock()
                    .is_ok_and(|mut state| state.queue_owner(doc))
            })
    }
}

impl Schedule {
    pub(super) fn publish_owner(
        &self,
        session: &mut EngineSession,
        doc: &ProjectDocument,
        cancelled: &AtomicBool,
        reporting: &Reporting<'_>,
    ) -> Result<(), String> {
        let revision = doc.revision();
        let (token, plan) = {
            let state = self.lock()?;
            let Some(token) = state
                .owner
                .pending
                .as_ref()
                .filter(|token| token.load(Ordering::Acquire) == revision)
            else {
                return Ok(());
            };
            (
                token.clone(),
                state
                    .plan
                    .clone()
                    .ok_or("Lost the active Orchestra plan.")?,
            )
        };
        let proposal = plan.prepare_owner_change(doc);
        if cancelled.load(Ordering::Acquire) || token.load(Ordering::Acquire) != revision {
            return Ok(());
        }
        reporting.check_health()?;
        self.check_health()?;
        let active = proposal.as_ref().is_ok_and(|p| p.active());
        let result = proposal
            .map_err(|error| DeliveryError::InvalidInput(error.to_string()))
            .and_then(|change| session.set_current_orchestra_owner(change, token.clone()));
        self.lock()?
            .finish_owner(&token, revision, active, result, reporting.log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Player;
    use blue_data::project::{ArrangementEdit, ProjectChange, ProjectOperation};

    fn start() -> (Player, Schedule, ProjectDocument) {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");
        assert!(doc.load_xml(xml, "scheduled.blue", "owner").ok);
        let mut player = Player::default();
        player.install_test_schedule(&doc, true);
        let schedule = player.server.as_ref().unwrap().schedule.clone().unwrap();
        (player, schedule, doc)
    }

    fn withdraw(doc: &mut ProjectDocument, remove: bool) -> ProjectChange {
        let target = doc.instrument_targets().remove(0).id;
        let action = if remove {
            ArrangementEdit::Remove { target }
        } else {
            ArrangementEdit::SetEnabled {
                target,
                enabled: false,
            }
        };
        doc.submit(ProjectOperation::Arrangement(doc.arrangement_patch(action)))
            .unwrap()
            .unwrap()
    }

    fn dispatch(player: &mut Player, doc: &ProjectDocument, change: &ProjectChange) {
        let kind = change.inverse.live_edit().unwrap();
        assert_eq!(kind, LiveEdit::Compiled);
        assert!(
            player
                .reconcile(Some((doc, kind)))
                .unwrap()
                .contains("sent to the running pass")
        );
        assert_eq!(player.test_pending_edits(), 1);
    }

    fn pop(schedule: &Schedule, active: bool) -> (Arc<AtomicU32>, u32) {
        let mut state = schedule.lock().unwrap();
        assert!(state.next_publication(true).is_none());
        let (kind, doc) = state.next_publication(false).unwrap();
        assert_eq!(kind, LiveEdit::Compiled);
        let plan = state.plan.as_ref().unwrap();
        let change = plan.prepare_owner_change(&doc).unwrap();
        plan.check_owner_change(&change, plan.score()).unwrap();
        assert_eq!(change.active(), active);
        let token = state.owner.pending.clone().unwrap();
        assert_eq!(token.load(Ordering::Acquire), change.revision());
        (token, change.revision())
    }

    fn receipt(request: u64) -> Result<(OrchestraApplied, u64), DeliveryError> {
        Ok((
            OrchestraApplied::Applied {
                request,
                revision: request,
                frame: 42,
                order: 1,
            },
            0,
        ))
    }

    #[test]
    fn use_and_removal_follow_history_without_claiming_a_body_request() {
        for remove in [false, true] {
            let (mut player, schedule, mut doc) = start();
            let mut change = withdraw(&mut doc, remove);
            for request in 1..=3 {
                dispatch(&mut player, &doc, &change);
                let active = request == 2;
                let (token, revision) = pop(&schedule, active);
                {
                    let mut state = schedule.lock().unwrap();
                    assert_eq!(state.owner.retired, active);
                    state
                        .finish_owner(&token, revision, active, receipt(request), &player.log)
                        .unwrap();
                    assert_eq!(state.owner.retired, !active);
                    assert_eq!(state.owner.request, request);
                    state.assignment.reconcile(0).unwrap();
                }
                change = doc.replay(&change.inverse).unwrap();
            }
        }
    }

    #[test]
    fn undo_supersedes_queued_and_in_flight_retirement_without_losing_a_late_receipt() {
        let (mut player, schedule, mut doc) = start();
        let off = withdraw(&mut doc, false);
        dispatch(&mut player, &doc, &off);
        let (token, rev) = pop(&schedule, false);
        let on = doc.replay(&off.inverse).unwrap();
        dispatch(&mut player, &doc, &on);
        let target = doc.instrument_targets().remove(0);
        assert_eq!(
            player.orchestra_apply_status(&doc, &target.id, target.text.as_deref().unwrap()),
            crate::engine::OrchestraApplyStatus::Unavailable
        );
        assert_ne!(token.load(Ordering::Acquire), rev);
        schedule
            .lock()
            .unwrap()
            .finish_owner(&token, rev, false, receipt(1), &player.log)
            .unwrap();
        let redo = doc.replay(&on.inverse).unwrap();
        dispatch(&mut player, &doc, &redo);
        let undo = doc.replay(&redo.inverse).unwrap();
        dispatch(&mut player, &doc, &undo);
        let (latest, revision) = pop(&schedule, true);
        let mut state = schedule.lock().unwrap();
        state
            .finish_owner(&latest, revision, true, receipt(2), &player.log)
            .unwrap();
        assert!(!state.owner.retired);
        assert!(state.owner.pending.is_none());
    }

    #[test]
    fn refusal_keeps_the_pass_and_lost_confirmation_retires_it() {
        let (mut player, schedule, mut doc) = start();
        let off = withdraw(&mut doc, true);
        dispatch(&mut player, &doc, &off);
        let (token, revision) = pop(&schedule, false);
        schedule
            .lock()
            .unwrap()
            .finish_owner(
                &token,
                revision,
                false,
                Err(DeliveryError::Unsupported),
                &player.log,
            )
            .unwrap();
        assert!(schedule.take_notice());
        assert!(schedule.active());
        assert!(!schedule.lock().unwrap().owner.retired);
        let on = doc.replay(&off.inverse).unwrap();
        dispatch(&mut player, &doc, &on);
        let (token, revision) = pop(&schedule, true);
        schedule.cancel_publications();
        assert_ne!(token.load(Ordering::Acquire), revision);
        assert!(
            schedule
                .lock()
                .unwrap()
                .finish_owner(
                    &token,
                    revision,
                    true,
                    Err(DeliveryError::Unresolved(EngineError::Worker)),
                    &player.log
                )
                .is_err()
        );
        assert!(!schedule.active());
    }

    fn add(player: &mut Player, doc: &mut ProjectDocument, id: &str) -> ProjectChange {
        let edit = ArrangementEdit::AddAt { id: id.into() };
        let change = doc
            .submit(ProjectOperation::Arrangement(doc.arrangement_patch(edit)))
            .unwrap()
            .unwrap();
        player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
        assert_eq!(player.test_pending_edits(), 0);
        change
    }

    #[test]
    fn paused_owner_change_survives_an_incompatible_assignment_until_undo() {
        for restore in [false, true] {
            let (mut player, schedule, mut doc) = start();
            let off = withdraw(&mut doc, false);
            dispatch(&mut player, &doc, &off);
            if restore {
                let (token, rev) = pop(&schedule, false);
                schedule
                    .lock()
                    .unwrap()
                    .finish_owner(&token, rev, false, receipt(1), &player.log)
                    .unwrap();
                let on = doc.replay(&off.inverse).unwrap();
                dispatch(&mut player, &doc, &on);
            }
            assert!(schedule.lock().unwrap().next_publication(true).is_none());
            let extra = add(&mut player, &mut doc, "2");
            assert!(player.out_of_date(None));
            let undo = doc.replay(&extra.inverse).unwrap();
            dispatch(&mut player, &doc, &undo);
            let (token, rev) = pop(&schedule, restore);
            assert_eq!(rev, doc.revision());
            let mut state = schedule.lock().unwrap();
            state
                .finish_owner(&token, rev, restore, receipt(2), &player.log)
                .unwrap();
            assert_eq!(state.owner.retired, !restore);
            assert!(state.next_publication(false).is_none());
            drop(state);
            // Undo of Add restores startup only in the re-enabled case.
            // The disabled branch is still a different authored state.
            assert_eq!(player.out_of_date(None), !restore);
        }
    }

    #[test]
    fn same_number_substitute_cannot_resume_an_interrupted_owner() {
        let (mut player, schedule, mut doc) = start();
        let off = withdraw(&mut doc, true);
        dispatch(&mut player, &doc, &off);
        let replacement = add(&mut player, &mut doc, "1");
        assert!(schedule.lock().unwrap().next_publication(false).is_none());
        let undo = doc.replay(&replacement.inverse).unwrap();
        dispatch(&mut player, &doc, &undo);
        let _ = pop(&schedule, false);
    }

    #[test]
    fn late_owner_receipts_settle_only_the_interrupted_intent() {
        for result in [
            receipt(1),
            Err(DeliveryError::Unsupported),
            Err(DeliveryError::Fenced),
        ] {
            let (mut player, schedule, mut doc) = start();
            let off = withdraw(&mut doc, false);
            dispatch(&mut player, &doc, &off);
            let (token, rev) = pop(&schedule, false);
            let extra = add(&mut player, &mut doc, "2");
            let undo = doc.replay(&extra.inverse).unwrap();
            dispatch(&mut player, &doc, &undo);
            let applied = result.is_ok();
            let fenced = matches!(result, Err(DeliveryError::Fenced));
            schedule
                .lock()
                .unwrap()
                .finish_owner(&token, rev, false, result, &player.log)
                .unwrap();
            assert_eq!(schedule.lock().unwrap().owner.retired, applied);
            assert_eq!(player.test_pending_edits(), usize::from(fenced || applied));
            if fenced || applied {
                let (current, revision) = pop(&schedule, false);
                let confirmation = if applied {
                    Ok((OrchestraApplied::Unchanged, 0))
                } else {
                    receipt(2)
                };
                let mut state = schedule.lock().unwrap();
                state
                    .finish_owner(&current, revision, false, confirmation, &player.log)
                    .unwrap();
                assert!(state.owner.retired);
            } else {
                let extra = add(&mut player, &mut doc, "2");
                let undo = doc.replay(&extra.inverse).unwrap();
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
                assert_eq!(player.test_pending_edits(), 0);
            }
        }
    }
}
