//! A scheduled Score has one worker, a bounded FIFO of committed snapshots
//! and its own publication receipts. Only the worker can advance applied.
mod assignment;
mod retirement;
pub(crate) use assignment::OrchestraApplyStatus;
mod track;
use super::{
    Log, OrdinaryPauseCommand, Reporting, capture, finish_pause_state, set_pause_available,
};
use blue_data::project::{
    CompileError, LiveEdit, LiveOrchestraPlan, ProjectDocument, ScheduledScore, SharedOrchestraBank,
};
use blue_host::engine::{
    DeliveryError, EngineError, EngineSession, OrchestraApplied, OrchestraRollback,
    ScheduledTransport,
};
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
    /// The live Orchestra that the pass started from.
    plan: Option<Arc<LiveOrchestraPlan>>,
    // A launcher owns only the assignment FIFO. It cannot publish scheduled
    // Score moves, Track replacements or structural owner changes.
    shared: Option<SharedOrchestraBank>,
    // Keyed by document assignment identity, including during admission.
    voices: std::collections::BTreeMap<String, assignment::Assignment>,
    input_only: bool,
    rollback: Option<OrchestraRollback>,
    active: bool,
    // The engine declined this schedule before publishing any revision.
    fallback: bool,
    // Every replacement must keep the startup's metering decision.
    metering: bool,
    // Score and Orchestra have independent native revisions. The queue
    // preserves history order across both, including Undo and Redo.
    orchestra: bool,
    assignment: assignment::Assignment,
    owner: retirement::Owner,
    document: String,
    observed: u32,
    observed_state: Option<blue_data::project::HistoryState>,
    requested: u32,
    applied: u32,
    pending: VecDeque<(LiveEdit, ProjectDocument)>,
    reveal: bool,
    orchestra_reveal: bool,
    track: track::Track,
}

#[derive(Clone, Default)]
pub(super) struct Schedule(Arc<Mutex<State>>);

impl crate::engine::Player {
    // An ended worker may still be installed until the next UI poll.
    fn publication_run(&self) -> Option<&super::Run> {
        self.position?;
        if self.clips_active() {
            return None;
        }
        self.server.as_ref().filter(|run| run.accepts_publication())
    }
}

impl Schedule {
    pub(super) fn new(
        document: &str,
        revision: u32,
        metering: bool,
        plan: Option<LiveOrchestraPlan>,
    ) -> Self {
        Self(Arc::new(Mutex::new(State {
            document: document.to_owned(),
            observed: revision,
            observed_state: plan.as_ref().map(LiveOrchestraPlan::history_state),
            plan: plan.map(Arc::new),
            metering,
            ..State::default()
        })))
    }

    #[cfg(test)]
    pub(super) fn observe_grid(&self, doc: &ProjectDocument) -> bool {
        self.lock().unwrap().observe(doc)
    }

    pub(super) fn catch_up(&self, doc: &ProjectDocument, kind: LiveEdit) {
        let Ok(mut state) = self.lock() else {
            return;
        };
        if state.document == doc.document_id() && state.observed < doc.revision() {
            state.cancel_track();
            state.observe_assignment(doc, kind);
            state.observed = doc.revision();
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, State>, String> {
        self.0
            .lock()
            .map_err(|_| "Scheduled Score lost its playback state. Play again.".to_owned())
    }

    /// UI queries can report unavailable, but the owner must retire this pass.
    pub(super) fn check_health(&self) -> Result<(), String> {
        self.lock().map(drop)
    }

    pub(super) fn active(&self) -> bool {
        self.lock().is_ok_and(|state| state.active)
    }

    pub(super) fn fallback_to_prepared(&self) -> Result<(), String> {
        self.lock()?.fallback = true;
        Ok(())
    }

    /// Stand in for a worker that observed the transport playing.
    #[cfg(test)]
    pub(super) fn activate(&self) {
        self.lock().unwrap().active = true;
    }

    #[cfg(test)]
    pub(super) fn serve(&self, orchestra: bool) {
        let mut state = self.lock().unwrap();
        state.active = true;
        state.orchestra = orchestra;
    }

    #[cfg(test)]
    pub(super) fn pending(&self) -> usize {
        self.lock().unwrap().pending.len()
    }

    /// The queued note moves, as a worker would take them.
    #[cfg(test)]
    pub(super) fn take_moves(&self) -> Vec<ProjectDocument> {
        let pending = std::mem::take(&mut self.lock().unwrap().pending);
        pending.into_iter().map(|(_, document)| document).collect()
    }

    #[cfg(test)]
    pub(super) fn metering(&self) -> bool {
        self.lock().unwrap().metering
    }

    pub(super) fn take_notice(&self) -> bool {
        let Ok(mut state) = self.lock() else {
            return false;
        };
        std::mem::take(&mut state.reveal) | std::mem::take(&mut state.orchestra_reveal)
    }

    pub(super) fn submit(
        &self,
        document: &ProjectDocument,
        kind: LiveEdit,
        log: &Log,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        if kind != LiveEdit::ScheduledNoteMove {
            return Err("Use Apply to Audio for an Orchestra edit.".into());
        }
        if state.plan.as_ref().and_then(|p| p.track_owner()).is_some() {
            return Err("Track edits require explicit Apply or replay.".into());
        }
        if !state.active || state.shared.is_some() || !state.observe(document) {
            return Err("Scheduled Score is no longer current.".into());
        }
        if state.pending.len() >= 8 {
            return Err("Too many pending Score changes.".into());
        }
        state.requested = document.revision();
        state.reveal = false;
        state.pending.push_back((kind, document.clone()));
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
        orchestra: Option<&LiveOrchestraPlan>,
        cancelled: &AtomicBool,
        reporting: Reporting<'_>,
    ) -> Result<(), String> {
        let Reporting {
            pause,
            current,
            log,
            ..
        } = &reporting;
        let mut applied = initial.revision;
        let mut last = initial;
        let mut run = None;
        let mut paused = false;
        let mut delivery = crate::engine::live::Delivery::default();
        while !cancelled.load(Ordering::Acquire) {
            self.check_health()?;
            reporting.check_health()?;
            if let Some((rx, published)) = pause {
                match reporting.next_pause(rx)? {
                    Some(OrdinaryPauseCommand::Pause) if !paused => match session.pause_scheduled()
                    {
                        Ok(next) => {
                            if !next.output.is_empty() {
                                capture(next.output.as_slice(), (*log).clone());
                            }
                            reporting.publish_meters(next.meters, next.meters_unavailable);
                            paused = next.transport == ScheduledTransport::Paused;
                            finish_pause_state(published, paused);
                            if next.transport == ScheduledTransport::Completed {
                                set_pause_available(published, false);
                            }
                        }
                        Err(EngineError::InvalidInput(msg))
                        | Err(EngineError::Rejected { message: msg, .. }) => {
                            finish_pause_state(published, paused);
                            notice(log, msg);
                        }
                        Err(e) => {
                            return Err(format!(
                                "Scheduled Score lost its performance. {e} Stop and Play again."
                            ));
                        }
                    },
                    Some(OrdinaryPauseCommand::Resume) if paused => {
                        match session.resume_scheduled() {
                            Ok(next) => {
                                if !next.output.is_empty() {
                                    capture(next.output.as_slice(), (*log).clone());
                                }
                                reporting.publish_meters(next.meters, next.meters_unavailable);
                                paused = next.transport == ScheduledTransport::Paused;
                                finish_pause_state(published, paused);
                                if next.transport == ScheduledTransport::Completed {
                                    set_pause_available(published, false);
                                }
                            }
                            Err(EngineError::InvalidInput(msg))
                            | Err(EngineError::Rejected { message: msg, .. }) => {
                                finish_pause_state(published, paused);
                                notice(log, msg);
                            }
                            Err(e) => {
                                return Err(format!(
                                    "Scheduled Score lost its performance. {e} Stop and Play again."
                                ));
                            }
                        }
                    }
                    Some(_) => finish_pause_state(published, paused),
                    None => {}
                }
            }
            let snapshot = session.scheduled_state().map_err(|e| {
                format!("Scheduled Score lost its performance. {e} Stop and Play again.")
            })?;
            if !snapshot.output.is_empty() {
                capture(snapshot.output.as_slice(), (*log).clone());
            }
            reporting.publish_meters(snapshot.meters, snapshot.meters_unavailable);
            if !paused && snapshot.transport == ScheduledTransport::Completed {
                if let Some((_, published)) = pause {
                    set_pause_available(published, false);
                }
                reporting.queue.finish_pass()?;
                let mut state = self.lock()?;
                state.active = false;
                if !state.pending.is_empty() {
                    return Err("Score ended before pending edits were applied. Play again.".into());
                }
                break;
            }
            let expected_transport = if paused {
                snapshot.transport == ScheduledTransport::Paused
            } else {
                matches!(
                    snapshot.transport,
                    ScheduledTransport::Playing | ScheduledTransport::Draining
                )
            };
            if !expected_transport
                || *run.get_or_insert((snapshot.run_token, snapshot.pass))
                    != (snapshot.run_token, snapshot.pass)
                || snapshot.applied_revision != applied
            {
                return Err("Scheduled Score lost its active run or revision. Play again.".into());
            }
            // `unix/scheduled.rs` returns pause-adjusted `origin_frame` and frozen `frame` while paused.
            let elapsed = snapshot
                .frame
                .checked_sub(snapshot.origin_frame)
                .ok_or("Invalid shared Score frame")? as f64
                / snapshot.sample_rate;
            let next = {
                let mut state = self.lock()?;
                if !state.active {
                    state.active = true;
                    state.orchestra = orchestra.is_some();
                    if orchestra.is_none() {
                        state.plan = None;
                    }
                    state.applied = last.revision;
                    state.requested = last.revision;
                    if let Some((_, published)) = pause {
                        set_pause_available(published, true);
                    }
                    report(log, &state);
                }
                if let Some(plan) = orchestra {
                    let voice = snapshot
                        .orchestra
                        .ok_or("Lost the live Orchestra map. Play again.")?;
                    if plan.track_owner().is_some() {
                        state.reconcile_track(voice.sounding_request)?;
                    } else {
                        if state.owner.retired == voice.active
                            || state.owner.request != voice.owner_request
                        {
                            return Err(
                                "Lost the confirmed Orchestra assignment. Play again.".into()
                            );
                        }
                        state.assignment.reconcile(voice.sounding_request)?;
                    }
                }
                state.observe_rollback(
                    snapshot.orchestra.and_then(|status| status.last_rollback),
                    log,
                );
                state.next_publication(paused)
            };
            current
                .lock()
                .map_err(|_| "Cannot publish shared Score position")?
                .elapsed = Some(elapsed);
            // Drain control edits before publishing a move or an explicit
            // definition. Later writes stay on this queue across the receipt.
            self.check_health()?;
            reporting.check_health()?;
            reporting.flush_edits(&mut delivery, &mut session)?;
            if !paused
                && orchestra.is_some_and(|plan| plan.track_owner().is_some())
                && self.publish_track(&mut session, cancelled, &reporting)?
            {
                continue;
            }
            if let Some((kind, document)) = next {
                if kind == LiveEdit::Orchestra {
                    self.publish_assignment(&mut session, &document, &last, cancelled, &reporting)?;
                    continue;
                }
                if kind == LiveEdit::Compiled {
                    self.publish_owner(&mut session, &document, cancelled, &reporting)?;
                    continue;
                }
                let metering = self.lock()?.metering;
                let prepare = |document: &ProjectDocument| {
                    let score = match orchestra {
                        Some(plan) => plan.note_move_score(document),
                        // Levels and gates written since the start are not structure.
                        None => document.prepare_scheduled_note_move(&last, metering),
                    }?;
                    score.note_move_from(&last)?;
                    Ok::<_, CompileError>(score)
                };
                let revision = document.revision();
                if document.document_id() != last.document || last.revision >= revision {
                    return Err("Scheduled Score received a stale revision. Play again.".into());
                }
                // An earlier edit may be waiting for the next Play. Hear the
                // move against what is sounding.
                let score = prepare(&document).or_else(|error| {
                    last.with_note_moves(&document)
                        .map_or(Err(error), |sounding| prepare(&sounding))
                });
                let score = match score {
                    Ok(score) => score,
                    Err(error) => {
                        let reason = DeliveryError::InvalidInput(error.to_string());
                        self.lock()?.complete(log, revision, Err(reason))?;
                        continue;
                    }
                };
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                self.check_health()?;
                reporting.check_health()?;
                let result = session.publish_scheduled(score.clone());
                if result.is_ok() {
                    last = score;
                }
                let mut state = self.lock()?;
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
    // Pausing leaves both assignments and moves in their original FIFO order.
    fn next_publication(&mut self, paused: bool) -> Option<(LiveEdit, ProjectDocument)> {
        if paused {
            None
        } else {
            self.pending.pop_front()
        }
    }

    fn observe(&mut self, doc: &ProjectDocument) -> bool {
        if self.document != doc.document_id()
            || self.observed.checked_add(1) != Some(doc.revision())
        {
            return false;
        }
        self.observe_assignment(doc, LiveEdit::ScheduledNoteMove);
        self.observed = doc.revision();
        true
    }

    fn observe_rollback(&mut self, event: Option<OrchestraRollback>, log: &Log) {
        if let Some(event) = event
            && self.rollback != Some(event)
        {
            self.rollback = Some(event);
            self.report_rollback(event, log);
        }
    }

    fn report_rollback(&mut self, event: OrchestraRollback, log: &Log) {
        self.orchestra_failure(
                log,
                format!(
                    "Orchestra request {} failed to initialize at frame {}. The engine restored the previous definition. Use Apply to Audio to retry or Play again.",
                    event.request, event.frame
                ),
            );
    }

    fn orchestra_failure(&mut self, log: &Log, message: String) {
        // A queued note move has its own replaceable status. Retain
        // Orchestra failures in the bounded output until read or evicted.
        self.orchestra_reveal = true;
        capture(format!("\n{message}\n").as_bytes(), log.clone());
    }

    fn complete_orchestra(
        &mut self,
        log: &Log,
        project_revision: u32,
        result: Result<OrchestraApplied, DeliveryError>,
    ) -> Result<(), String> {
        let detail = match result {
            Ok(OrchestraApplied::Unchanged) => "definition unchanged".to_owned(),
            Ok(OrchestraApplied::Applied {
                request,
                revision,
                frame,
                ..
            }) => format!(
                "applied definition {revision} at frame {frame} for subsequent notes (request {request})"
            ),
            Err(DeliveryError::Unresolved(error)) => {
                return Err(format!(
                    "Orchestra replacement could not be confirmed. Play again. {error}"
                ));
            }
            Err(error) => {
                self.orchestra_failure(log, format!("Orchestra project revision {project_revision} could not apply. The previous definition continues. {error}"));
                return Ok(());
            }
        };
        notice(
            log,
            format!("Orchestra project revision {project_revision} · {detail}"),
        );
        Ok(())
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
    fn poisoned_schedule_retires_queued_work_and_cannot_affect_replay() {
        use crate::engine::{MachineApplyStatus, Player};
        use blue_data::project::{ClipsEdit, ProjectOperation};

        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml("<blueData/>", "grid.blue", "grid").ok);
        let schedule = Schedule::new(doc.document_id(), doc.revision(), false, None);
        schedule.activate();
        let mut player = Player::default();
        player.set_test_pass(0.5);
        let run = player.server.as_mut().unwrap();
        run.schedule = Some(schedule.clone());
        let token = run.token();
        let edit = doc.clips_patch(ClipsEdit::CreateScene {});
        doc.submit(ProjectOperation::Clips(edit)).unwrap().unwrap();
        schedule
            .submit(&doc, LiveEdit::ScheduledNoteMove, &player.log)
            .unwrap();
        assert_eq!(schedule.pending(), 1);
        let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut state = schedule.lock().unwrap();
            state.reveal = true;
            panic!("injected scheduled coordination failure");
        }));
        assert!(fault.is_err());
        let error = schedule.check_health().unwrap_err();
        assert!(!schedule.active());
        assert!(player.orchestra_apply_run().is_none());
        assert!(!schedule.take_notice());
        schedule.catch_up(&doc, LiveEdit::Stored);
        assert_eq!(
            schedule.submit(&doc, LiveEdit::ScheduledNoteMove, &player.log),
            Err(error)
        );
        assert!(player.track_apply_run().is_none());
        assert_eq!(
            player.track_apply_status(&doc, "track"),
            MachineApplyStatus::Unavailable
        );
        player.apply_track_body(&doc, "track");
        player.cancel_track_apply("track");
        player.poll_test_server();
        assert!(token.load(Ordering::Acquire));
        assert!(player.server.is_none());
        assert!(player.failed);

        let replay = Schedule::new(doc.document_id(), doc.revision(), false, None);
        replay.activate();
        player.set_test_pass(0.0);
        player.server.as_mut().unwrap().schedule = Some(replay.clone());
        assert!(schedule.check_health().is_err());
        player.poll_test_server();
        assert!(player.server.is_some());
        assert!(replay.active());
        assert_eq!(replay.pending(), 0);
    }

    #[test]
    fn dormant_edits_advance_only_the_document_before_and_during_play() {
        use blue_data::project::{ClipsEdit, ProjectOperation};
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml("<blueData/>", "grid.blue", "grid").ok);
        let schedule = Schedule::new(doc.document_id(), doc.revision(), false, None);
        let edit = doc.clips_patch(ClipsEdit::CreateScene {});
        let change = doc.submit(ProjectOperation::Clips(edit)).unwrap().unwrap();
        assert!(schedule.observe_grid(&doc));
        assert!(!schedule.observe_grid(&doc));
        schedule.activate();
        let undo = doc.replay(&change.inverse).unwrap();
        assert!(schedule.observe_grid(&doc));
        assert_eq!(schedule.pending(), 0);
        doc.replay(&undo.inverse).unwrap();
        // The next audible snapshot may follow two unpublished revisions.
        schedule
            .submit(&doc, LiveEdit::ScheduledNoteMove, &Log::default())
            .unwrap();
        assert_eq!(schedule.pending(), 1);
        assert!(
            schedule
                .submit(&doc, LiveEdit::ScheduledNoteMove, &Log::default())
                .is_err()
        );
    }

    #[test]
    fn successful_note_move_does_not_clear_orchestra_failure() {
        let schedule = Schedule::new("owner", 1, false, None);
        let log = Log::default();
        schedule
            .lock()
            .unwrap()
            .complete_orchestra(&log, 2, Err(DeliveryError::Rejected("body refused".into())))
            .unwrap();
        schedule
            .lock()
            .unwrap()
            .complete(
                &log,
                3,
                Ok(ScheduledApplied {
                    revision: 3,
                    frame: 256,
                }),
            )
            .unwrap();
        assert!(schedule.take_notice());
        assert!(!schedule.take_notice());
        let message = log.lock().unwrap().snapshot().unwrap();
        assert!(message.contains("applied revision 3") && message.contains("body refused"));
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
