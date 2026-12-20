//! A scheduled Score has one worker, a bounded FIFO of committed snapshots
//! and its own publication receipts. Only the worker can advance applied.
use super::{Log, Observation, capture};
use blue_data::project::{ProjectDocument, ScheduledScore};
use blue_host::engine::{DeliveryError, EngineSession, ScheduledTransport};
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Default)]
struct State {
    active: bool,
    // Every project revision is observed. Only note moves are sent to the engine.
    document: String,
    observed: u32,
    requested: u32,
    applied: u32,
    pending: VecDeque<ProjectDocument>,
    reveal: bool,
}

#[derive(Clone, Default)]
pub(super) struct Schedule(Arc<Mutex<State>>);

impl Schedule {
    pub(super) fn new(document: &str, revision: u32) -> Self {
        Self(Arc::new(Mutex::new(State {
            document: document.to_owned(),
            observed: revision,
            ..State::default()
        })))
    }

    pub(super) fn observe_grid(&self, doc: &ProjectDocument) -> bool {
        self.lock().observe(doc)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn active(&self) -> bool {
        self.lock().active
    }

    pub(super) fn take_notice(&self) -> bool {
        std::mem::take(&mut self.lock().reveal)
    }

    pub(super) fn submit(&self, document: &ProjectDocument, log: &Log) -> Result<(), String> {
        let mut state = self.lock();
        if !state.active || !state.observe(document) {
            return Err("Scheduled Score is no longer current.".into());
        }
        if state.pending.len() >= 8 {
            return Err("Too many pending Score changes.".into());
        }
        state.requested = document.revision();
        state.reveal = false;
        state.pending.push_back(document.clone());
        notice(
            log,
            format!(
                "Scheduled Score requested revision {} · applied revision {}",
                state.requested, state.applied
            ),
        );
        Ok(())
    }

    pub(super) fn perform(
        &self,
        mut session: EngineSession,
        initial: ScheduledScore,
        cancelled: &AtomicBool,
        current: &Mutex<Observation>,
        log: &Log,
    ) -> Result<(), String> {
        let mut applied = initial.revision;
        let mut last = initial;
        let mut run = None;
        while !cancelled.load(Ordering::Acquire) {
            let snapshot = session.scheduled_state().map_err(|e| {
                format!("Scheduled Score lost its performance. {e} Stop and Play again.")
            })?;
            if !snapshot.output.is_empty() {
                capture(snapshot.output.as_slice(), log.clone());
            }
            if snapshot.transport == ScheduledTransport::Completed {
                let mut state = self.lock();
                state.active = false;
                if !state.pending.is_empty() {
                    return Err("Score ended before pending edits were applied. Play again.".into());
                }
                break;
            }
            if !matches!(
                snapshot.transport,
                ScheduledTransport::Playing | ScheduledTransport::Draining
            ) || *run.get_or_insert((snapshot.run_token, snapshot.pass))
                != (snapshot.run_token, snapshot.pass)
                || snapshot.applied_revision != applied
            {
                return Err("Scheduled Score lost its active run or revision. Play again.".into());
            }
            let elapsed = snapshot
                .frame
                .checked_sub(snapshot.origin_frame)
                .ok_or("Invalid shared Score frame")? as f64
                / snapshot.sample_rate;
            let next = {
                let mut state = self.lock();
                if !state.active {
                    state.active = true;
                    state.applied = last.revision;
                    state.requested = last.revision;
                    report(log, &state);
                }
                state.pending.pop_front()
            };
            current
                .lock()
                .map_err(|_| "Cannot publish shared Score position")?
                .elapsed = Some(elapsed);
            if let Some(document) = next {
                let score = document.prepare_scheduled_score().map_err(|e| {
                    format!("Scheduled Score is incompatible with this edit. {e} Play again.")
                })?;
                let revision = score.revision;
                if score.document != last.document || last.revision >= revision {
                    return Err("Scheduled Score received a stale revision. Play again.".into());
                }
                score
                    .note_move_from(&last)
                    .map_err(|e| format!("Incompatible scheduled edit. {e} Play again."))?;
                last = score;
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                let result = session.publish_scheduled(last.clone());
                let mut state = self.lock();
                state.complete(log, revision, result)?;
                applied = state.applied;
            } else {
                thread::park_timeout(Duration::from_millis(16));
            }
        }
        if !cancelled.load(Ordering::Acquire) {
            session.stop().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl State {
    fn observe(&mut self, doc: &ProjectDocument) -> bool {
        if self.document != doc.document_id()
            || self.observed.checked_add(1) != Some(doc.revision())
        {
            return false;
        }
        self.observed = doc.revision();
        true
    }

    fn complete(
        &mut self,
        log: &Log,
        revision: u32,
        result: Result<blue_host::engine::ScheduledApplied, DeliveryError>,
    ) -> Result<(), String> {
        match result {
            Ok(receipt) if receipt.revision == revision => {
                self.applied = receipt.revision;
                self.reveal = false;
                report(log, self);
            }
            Err(DeliveryError::Unresolved(error)) => {
                return Err(format!(
                    "Scheduled Score revision {revision} could not be confirmed before the onset. Last confirmed revision {}. Play again. {error}",
                    self.applied
                ));
            }
            Err(error) if self.requested == revision => {
                self.reveal = true;
                notice(
                    log,
                    format!(
                        "Scheduled Score requested revision {revision} · applied revision {}. Stop and Play again to hear the edit. {error}",
                        self.applied
                    ),
                );
            }
            // A more recent edit is waiting. Keep its status visible.
            Err(_) => report(log, self),
            Ok(_) => return Err("Scheduled Score receipt mismatch. Play again.".into()),
        }
        Ok(())
    }
}

fn notice(log: &Log, text: String) {
    log.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .notice(text);
}

fn report(log: &Log, state: &State) {
    notice(
        log,
        format!(
            "Scheduled Score applied revision {} · requested revision {}",
            state.applied, state.requested
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_host::engine::{EngineError, ScheduledApplied};

    #[test]
    fn dormant_edits_advance_only_the_document_before_and_during_play() {
        use blue_data::project::{ClipsEdit, ProjectOperation};
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml("<blueData/>", "grid.blue", "grid").ok);
        let schedule = Schedule::new(doc.document_id(), doc.revision());
        let edit = doc.clips_patch(ClipsEdit::CreateScene {});
        let change = doc.submit(ProjectOperation::Clips(edit)).unwrap().unwrap();
        assert!(schedule.observe_grid(&doc));
        assert!(!schedule.observe_grid(&doc));
        schedule.lock().active = true;
        let undo = doc.replay(&change.inverse).unwrap();
        assert!(schedule.observe_grid(&doc));
        assert!(schedule.lock().pending.is_empty());
        doc.replay(&undo.inverse).unwrap();
        // The next audible snapshot may follow two unpublished revisions.
        schedule.submit(&doc, &Log::default()).unwrap();
        assert_eq!(schedule.lock().pending.len(), 1);
        assert!(schedule.submit(&doc, &Log::default()).is_err());
    }

    #[test]
    fn queued_undo_supersedes_rejection_but_never_hides_uncertainty() {
        let log = Log::default();
        let mut state = State {
            requested: 3,
            applied: 1,
            ..State::default()
        };
        let rejected = || Err(DeliveryError::Rejected("late".into()));
        state.complete(&log, 2, rejected()).unwrap();
        assert!(!state.reveal);
        let status = || log.lock().unwrap().snapshot().unwrap();
        assert!(status().contains("requested revision 3"));
        state.complete(&log, 3, rejected()).unwrap();
        assert!(state.reveal);
        assert!(status().contains("Stop and Play again"));
        state.requested = 4;
        state
            .complete(
                &log,
                4,
                Ok(ScheduledApplied {
                    revision: 4,
                    frame: 123,
                }),
            )
            .unwrap();
        assert!(!state.reveal);
        assert!(status().contains("applied revision 4"));
        state.requested = 6;
        let failure = DeliveryError::Unresolved(EngineError::Timeout("publish"));
        let error = state.complete(&log, 5, Err(failure)).unwrap_err();
        assert!(error.contains("Last confirmed revision 4"));
    }
}
