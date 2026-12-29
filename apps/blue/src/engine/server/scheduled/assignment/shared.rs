//! Explicit body publication from the Clip launcher worker.
use super::*;

use blue_host::engine::OrchestraState;

impl State {
    fn reconcile_voices(
        &mut self,
        voices: &[(u32, OrchestraState)],
        log: &Log,
    ) -> Result<(), String> {
        let bank = self
            .shared
            .clone()
            .ok_or("Lost the shared Orchestra plan.")?;
        if voices.len() != self.voices.len()
            || voices
                .iter()
                .map(|(n, _)| *n)
                .ne(bank.voices().map(|p| p.target()))
        {
            return Err("Lost the shared Orchestra target map. Play again.".into());
        }
        for (plan, (_, status)) in bank.voices().zip(voices) {
            if status
                .last_rollback
                .is_some_and(|r| r.target != plan.target())
            {
                return Err("Lost the shared Orchestra owner. Play again.".into());
            }
            let assignment = self
                .voices
                .get_mut(&plan.owner().to_opaque_id())
                .ok_or("Lost the shared Orchestra assignment.")?;
            if !assignment
                .dispatch
                .confirmed(status.active, status.owner_request)
            {
                return Err("Lost the shared Orchestra dispatch. Play again.".into());
            }
            assignment.reconcile(status.sounding_request)?;
            if let Some(event) = status.last_rollback
                && assignment.rollback != Some(event)
            {
                assignment.rollback = Some(event);
                self.report_rollback(event, log);
            }
        }
        Ok(())
    }
}

impl Schedule {
    pub(in crate::engine::server) fn launcher(doc: &ProjectDocument, metering: bool) -> Self {
        let mut voices = std::collections::BTreeMap::new();
        for row in doc.instrument_targets() {
            if !row.enabled || row.kind != "blue.orchestra.GenericInstrument" || row.text.is_none()
            {
                voices.clear();
                break;
            }
            voices.insert(
                row.id,
                Assignment {
                    launcher_startup: row.text,
                    ..Default::default()
                },
            );
        }
        Self(Arc::new(Mutex::new(State {
            document: doc.document_id().to_owned(),
            observed: doc.revision(),
            metering,
            voices,
            ..State::default()
        })))
    }

    // This decision is final for this run. Keep the original body only
    // for stale detection, including commits that raced the decision.
    pub(in crate::engine::server) fn elect_input_only(&self, log: &Log) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.active || state.plan.is_some() {
            return Err("Cannot replace a running Orchestra with input-only playback.".into());
        }
        state.input_only = true;
        if state.voices.values().any(Assignment::waiting) {
            notice(log, crate::engine::live::DEFERRED.into());
            state.orchestra_reveal = true;
        }
        Ok(())
    }

    pub(in crate::engine::server) fn install_shared(
        &self,
        bank: SharedOrchestraBank,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        let first = bank
            .voices()
            .next()
            .ok_or("Missing shared Orchestra startup.")?;
        if state.active
            || state.input_only
            || state.plan.is_some()
            || state.observed < first.revision()
            || bank.voices().count() != state.voices.len()
            || bank.voices().any(|p| {
                state
                    .voices
                    .get(&p.owner().to_opaque_id())
                    .and_then(|a| a.launcher_startup.as_deref())
                    != Some(p.authored_body())
            })
        {
            return Err("The shared Orchestra launch changed.".into());
        }
        if state.observed == first.revision() {
            state.observed_state = Some(first.history_state());
        }
        state.shared = Some(bank);
        state.active = true;
        state.orchestra = true;
        Ok(())
    }

    // Only this launcher worker touches the engine. Never hold the UI queue
    // lock during compilation, admission or confirmation.
    pub(in crate::engine::server) fn deliver_shared(
        &self,
        session: &mut EngineSession,
        cancelled: &AtomicBool,
        log: &Log,
    ) -> Result<bool, String> {
        let voices = session
            .shared_orchestra_states()
            .map_err(|e| e.to_string())?;
        let (plan, doc, token) = {
            let mut state = self.lock()?;
            state.reconcile_voices(&voices, log)?;
            let Some((kind, doc)) = state.next_publication(false) else {
                return Ok(false);
            };
            if kind == LiveEdit::Compiled {
                let job = state.shared_job(doc.revision())?;
                drop(state);
                return self.deliver_owner(session, job, &doc, cancelled, log);
            }
            if kind != LiveEdit::Orchestra {
                return Err("Unexpected Clip Orchestra request.".into());
            }
            let (id, pending) = state
                .voices
                .iter()
                .find_map(|(id, a)| a.pending.as_ref().map(|p| (id, p)))
                .ok_or("Lost the pending Clip Orchestra request.")?;
            let plan = state
                .shared
                .as_ref()
                .and_then(|bank| bank.select(id))
                .ok_or("Lost the selected shared Orchestra plan.")?;
            (plan, doc, pending.token.clone())
        };
        let revision = doc.revision();
        let current =
            || !cancelled.load(Ordering::Acquire) && token.load(Ordering::Acquire) == revision;
        if !current() {
            if let Some(a) = self.lock()?.pending_assignment_mut() {
                a.pending = None;
            }
            return Ok(false);
        }
        let candidate = plan.prepare_replacement(&doc);
        if !current() {
            if let Some(a) = self.lock()?.pending_assignment_mut() {
                a.pending = None;
            }
            return Ok(false);
        }
        self.check_health()?;
        let result = candidate
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|next| session.replace_shared_orchestra(next, token.clone()));
        self.lock()?
            .finish_assignment(revision, &token, result, log)?;
        Ok(true)
    }
}

#[cfg(test)]
impl Schedule {
    pub(in crate::engine::server) fn poll_test_voices(
        &self,
        voices: &[(u32, OrchestraState)],
        log: &Log,
    ) -> Result<(), String> {
        self.lock()?.reconcile_voices(voices, log)
    }
}
