//! A shared voice keeps its compiled strip and body during withdrawal.
//! Only the launcher worker changes confirmed dispatch. A superseding
//! history edge fences a pending request but cannot retract an adoption.
use super::*;
use blue_data::project::SharedLiveOrchestraPlan;

#[derive(Default)]
pub(super) struct Dispatch {
    withdrawn: bool,
    retired: bool,
    request: u64,
    pending: Option<Arc<AtomicU32>>,
    // A temporary layout mismatch fences delivery without withdrawing
    // intent. Keep the original token to identify a late refusal even
    // after a compatible Undo has queued a fresh snapshot.
    interrupted: Option<Arc<AtomicU32>>,
}

impl Dispatch {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn waiting(&self) -> bool {
        self.pending() || self.interrupted.is_some() || self.retired != self.withdrawn
    }
    pub(super) fn confirmed(&self, active: bool, request: u64) -> bool {
        self.retired != active && self.request == request
    }

    pub(super) fn cancel(&mut self) {
        self.interrupted = None;
        if let Some(token) = self.pending.take() {
            token.fetch_xor(u32::MAX, Ordering::Release);
        }
    }
}

pub(super) struct Job {
    plan: SharedLiveOrchestraPlan,
    token: Arc<AtomicU32>,
    active: bool,
    revision: u32,
}

enum Edge {
    Withdraw,
    Restore,
}

impl State {
    // Only one structural difference from startup is proven. Never turn a
    // second missing owner, replacement or renumber into a restoration.
    fn queue_shared_owner(&mut self, doc: &ProjectDocument) -> Option<Edge> {
        if !self.active
            || !self.orchestra
            || self.document != doc.document_id()
            || self.observed.checked_add(1) != Some(doc.revision())
        {
            return None;
        }
        let bank = self.shared.as_ref()?;
        let (id, active) = bank.voices().find_map(|plan| {
            let id = plan.owner().to_opaque_id();
            let previous = &self.voices.get(&id)?.dispatch;
            let active = plan.owner_enabled(doc)?;
            let resume = previous.interrupted.is_some() && !previous.pending();
            (previous.withdrawn == active || resume).then_some((id, active))
        })?;
        if self
            .voices
            .iter()
            .any(|(other, a)| other != &id && (a.dispatch.withdrawn || a.dispatch.waiting()))
        {
            return None;
        }
        self.observe_assignment(doc, LiveEdit::Compiled);
        self.observed = doc.revision();
        let a = self.voices.get_mut(&id)?;
        if a.dispatch.withdrawn == active {
            // A genuine opposite edge never inherits an earlier refusal.
            a.dispatch.interrupted = None;
        }
        a.dispatch.withdrawn = !active;
        a.dispatch.pending = Some(Arc::new(AtomicU32::new(doc.revision())));
        self.pending.push_back((LiveEdit::Compiled, doc.clone()));
        Some(if active {
            Edge::Restore
        } else {
            Edge::Withdraw
        })
    }

    pub(super) fn fence_shared_owner(&mut self, doc: &ProjectDocument) {
        let Some(bank) = &self.shared else {
            return;
        };
        let contiguous = self.observed.checked_add(1) == Some(doc.revision());
        for (id, a) in &mut self.voices {
            let dispatch = &mut a.dispatch;
            if !contiguous {
                dispatch.interrupted = None;
            }
            let Some(token) = &dispatch.pending else {
                continue;
            };
            let active = bank.select(id).and_then(|v| v.owner_enabled(doc));
            if active == Some(!dispatch.withdrawn) && contiguous {
                continue;
            }
            if active.is_none() && contiguous {
                // A queued retry cannot have reached the host. Its prior
                // job may still be in flight across repeated interruptions.
                let queued = self
                    .pending
                    .iter()
                    .any(|(kind, _)| *kind == LiveEdit::Compiled);
                if !queued || dispatch.interrupted.is_none() {
                    dispatch.interrupted = Some(token.clone());
                }
            } else {
                dispatch.interrupted = None;
            }
            token.fetch_xor(u32::MAX, Ordering::Release);
            dispatch.pending = None;
            self.pending.retain(|(kind, _)| *kind != LiveEdit::Compiled);
        }
    }

    pub(super) fn shared_job(&self, revision: u32) -> Result<Job, String> {
        let (id, dispatch) = self
            .voices
            .iter()
            .find(|(_, a)| a.dispatch.pending())
            .map(|(id, a)| (id, &a.dispatch))
            .ok_or("Lost shared assignment request.")?;
        let token = dispatch
            .pending
            .clone()
            .filter(|t| t.load(Ordering::Acquire) == revision)
            .ok_or("Lost shared assignment revision.")?;
        let plan = self
            .shared
            .as_ref()
            .and_then(|b| b.select(id))
            .ok_or("Lost shared assignment plan.")?;
        Ok(Job {
            plan,
            token,
            active: !dispatch.withdrawn,
            revision,
        })
    }

    fn finish_shared_owner(
        &mut self,
        job: &Job,
        result: Result<(OrchestraApplied, u64), DeliveryError>,
        log: &Log,
    ) -> Result<(), String> {
        let a = self
            .voices
            .get_mut(&job.plan.owner().to_opaque_id())
            .ok_or("Lost shared assignment.")?;
        let current = a
            .dispatch
            .pending
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, &job.token));
        let interrupted = a
            .dispatch
            .interrupted
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, &job.token));
        if current {
            a.dispatch.interrupted = None;
            a.dispatch.pending = None;
        }
        let target = job.plan.target();
        match result {
            Ok((receipt, sounding)) => {
                a.reconcile(sounding)?;
                match receipt {
                    OrchestraApplied::Applied { request, .. } => {
                        a.previous = None;
                        a.dispatch.request = request;
                        a.dispatch.retired = !job.active;
                    }
                    OrchestraApplied::Unchanged if a.dispatch.retired == job.active => {
                        return Err("Unexpected shared assignment state. Play again.".into());
                    }
                    OrchestraApplied::Unchanged => {}
                }
                if current {
                    let status = if job.active { "restored" } else { "retired" };
                    notice(
                        log,
                        format!("Orchestra instrument {target} {status} for subsequent notes."),
                    );
                }
            }
            Err(DeliveryError::Unresolved(error)) => {
                self.active = false;
                return Err(format!(
                    "Shared assignment change could not be confirmed. Play again. {error}"
                ));
            }
            Err(DeliveryError::Fenced) if !current => {}
            Err(error) if current || interrupted => {
                // A conclusive refusal ends only this intent. The worker
                // cannot have popped its successor while awaiting this reply.
                a.dispatch.cancel();
                self.pending.retain(|(kind, _)| *kind != LiveEdit::Compiled);
                self.orchestra_failure(
                    log,
                    format!(
                        "Orchestra instrument {target} could not change. Play again to hear the edit. {error}"
                    ),
                );
            }
            Err(_) => {}
        }
        Ok(())
    }
}

impl Schedule {
    pub(super) fn deliver_owner(
        &self,
        session: &mut EngineSession,
        job: Job,
        doc: &ProjectDocument,
        cancelled: &AtomicBool,
        log: &Log,
    ) -> Result<bool, String> {
        let current = || {
            !cancelled.load(Ordering::Acquire) && job.token.load(Ordering::Acquire) == job.revision
        };
        if !current() {
            return Ok(false);
        }
        let proposal = job.plan.prepare_owner_change(doc);
        if !current() {
            return Ok(false);
        }
        self.check_health()?;
        let result = proposal
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|change| session.set_shared_orchestra_owner(change, job.token.clone()));
        self.lock()?.finish_shared_owner(&job, result, log)?;
        Ok(true)
    }
}

impl Player {
    pub(in crate::engine) fn queue_shared_owner(&self, doc: &ProjectDocument) -> bool {
        if !self.clips_active() {
            return false;
        }
        let edge = self
            .assignment_schedule()
            .and_then(|s| s.lock().ok()?.queue_shared_owner(doc));
        match edge {
            None => false,
            Some(Edge::Withdraw) => true,
            Some(Edge::Restore) => {
                // Supersede both settled refusals and preparations still in
                // flight. The refresher revalidates all clips; never clear
                // a refusal just because its assignment came back.
                self.refresh_restored_clips(doc);
                true
            }
        }
    }
}

#[cfg(test)]
impl Schedule {
    // Hold a popped job independently of the queue so tests can exercise
    // Undo between host submission and receipt.
    pub(in crate::engine::server) fn pop_test_owner(
        &self,
        target: u32,
        active: bool,
    ) -> impl FnOnce(Result<Option<u64>, DeliveryError>, u64, &Log) + use<> {
        let mut state = self.lock().unwrap();
        let (kind, doc) = state.next_publication(false).unwrap();
        assert_eq!(kind, LiveEdit::Compiled);
        let job = state.shared_job(doc.revision()).unwrap();
        let change = job.plan.prepare_owner_change(&doc).unwrap();
        assert_eq!(change.active(), active);
        assert_eq!(change.target(), target);
        let schedule = self.clone();
        move |receipt, sounding, log| {
            let result = receipt.map(|request| {
                (
                    request.map_or(OrchestraApplied::Unchanged, |request| {
                        OrchestraApplied::Applied {
                            request,
                            revision: request,
                            frame: 100,
                            order: 1,
                        }
                    }),
                    sounding,
                )
            });
            schedule
                .lock()
                .unwrap()
                .finish_shared_owner(&job, result, log)
                .unwrap();
        }
    }
}
