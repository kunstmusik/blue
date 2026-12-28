//! Explicit body publication from the Clip launcher worker.
use super::*;

impl Schedule {
    pub(in crate::engine::server) fn launcher(doc: &ProjectDocument, metering: bool) -> Self {
        let mut rows = doc.instrument_targets().into_iter();
        let mut assignment = Assignment::default();
        if rows.len() == 1
            && let Some(row) = rows.next()
            && row.enabled
            && row.kind == "blue.orchestra.GenericInstrument"
            && let Some(text) = row.text
        {
            assignment.launcher_startup = Some((row.id, text));
        }
        Self(Arc::new(Mutex::new(State {
            document: doc.document_id().to_owned(),
            observed: doc.revision(),
            metering,
            assignment,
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
        state.assignment.input_only = true;
        if let Some((_, initial)) = &state.assignment.launcher_startup
            && state
                .assignment
                .committed
                .as_ref()
                .is_some_and(|body| body != initial)
        {
            notice(log, crate::engine::live::DEFERRED.into());
            state.orchestra_reveal = true;
        }
        Ok(())
    }

    pub(in crate::engine::server) fn install_shared(
        &self,
        voice: SharedLiveOrchestraPlan,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.active
            || state.assignment.input_only
            || state.plan.is_some()
            || state.observed < voice.revision()
        {
            return Err("The shared Orchestra launch changed.".into());
        }
        if state.observed == voice.revision() {
            state.observed_state = Some(voice.history_state());
        }
        state.assignment.launcher_startup = None;
        state.shared = Some(Arc::new(voice));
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
        let voice = session
            .shared_orchestra_state()
            .map_err(|e| e.to_string())?;
        if !voice.active || voice.owner_request != 0 {
            return Err("Lost the shared Orchestra owner. Play again.".into());
        }
        let (plan, doc, token) = {
            let mut state = self.lock()?;
            state.assignment.reconcile(voice.sounding_request)?;
            state.observe_rollback(voice.last_rollback, log);
            let Some((kind, doc)) = state.next_publication(false) else {
                return Ok(false);
            };
            if kind != LiveEdit::Orchestra {
                return Err("Unexpected Clip Orchestra request.".into());
            }
            let pending = state
                .assignment
                .pending
                .as_ref()
                .ok_or("Lost the pending Clip Orchestra request.")?;
            let plan = state
                .shared
                .clone()
                .ok_or("Lost the shared Orchestra plan.")?;
            (plan, doc, pending.token.clone())
        };
        let revision = doc.revision();
        let current =
            || !cancelled.load(Ordering::Acquire) && token.load(Ordering::Acquire) == revision;
        if !current() {
            self.lock()?.assignment.pending = None;
            return Ok(false);
        }
        let candidate = plan.prepare_replacement(&doc);
        if !current() {
            self.lock()?.assignment.pending = None;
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
