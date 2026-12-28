//! Explicit assignment edits for a scheduled Score or Clip launcher. The queue owns a detached
//! snapshot. Its request survives editor changes and is fenced by Run::drop.
//! Only the owning playback worker advances the sounding version.
mod dispatch;
mod shared;
use super::*;
use crate::engine::Player;
use std::sync::atomic::AtomicU32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OrchestraApplyStatus {
    Unavailable,
    Loaded,
    Modified,
    Applying,
    Failed(String),
    NextPlay(String),
}

use OrchestraApplyStatus as Status;

struct Request {
    revision: u32,
    token: Arc<AtomicU32>,
    body: String,
}

struct Version {
    request: u64,
    body: String,
}

#[derive(Default)]
pub(super) struct Assignment {
    pending: Option<Request>,
    // A parked launcher compares committed text, never the editor draft,
    // against the latest receipt. None retains the original startup body.
    committed: Option<String>,
    // A source commit can arrive before the launcher installs its voice.
    // Retain original text for replay comparison, never to authorize Apply.
    launcher_startup: Option<String>,
    rollback: Option<OrchestraRollback>,
    dispatch: dispatch::Dispatch,
    sounding: Option<Version>,
    previous: Option<Version>,
    failed: Option<(String, String)>,
    // A rollback and the most recent explicit refusal can coexist.
    rolled_back: Option<String>,
    changed_dependencies: bool,
    last_program_change: u32,
    unsupported: Option<(u32, String)>,
}

impl Assignment {
    fn waiting(&self) -> bool {
        let initial = self.launcher_startup.as_deref();
        self.dispatch.waiting()
            || self.pending.is_some()
            || self.committed.as_deref().or(initial)
                != self.sounding.as_ref().map(|v| v.body.as_str()).or(initial)
    }

    fn status(&self, initial: &str, body: &str) -> Status {
        if self.changed_dependencies {
            return Status::NextPlay(
                "The instrument's fixed controls or dependencies changed.".into(),
            );
        }
        if let Some((rev, reason)) = &self.unsupported
            && *rev >= self.last_program_change
        {
            return Status::NextPlay(reason.clone());
        }
        let confirmed = self.sounding.as_ref().map_or(initial, |v| v.body.as_str());
        if let Some(request) = &self.pending {
            // Returning to the sounding text does not cancel the other request.
            return if request.body == body || confirmed == body {
                Status::Applying
            } else {
                Status::Modified
            };
        }
        if confirmed == body {
            return Status::Loaded;
        }
        if let Some((failed, reason)) = &self.failed
            && failed == body
        {
            return Status::Failed(reason.clone());
        }
        if self.rolled_back.as_deref() == Some(body) {
            return Status::Failed(
                "Initialization failed. The previous definition was restored.".into(),
            );
        }
        Status::Modified
    }

    // The host may have observed rollback between our snapshot and Apply,
    // even on an unchanged reply. No other map change is possible.
    pub(super) fn reconcile(&mut self, request: u64) -> Result<(), String> {
        if self.sounding.as_ref().map_or(0, |v| v.request) == request {
            return Ok(());
        }
        if self.previous.as_ref().map(|v| v.request) != Some(request) {
            return Err("Lost the sounding Orchestra definition. Play again.".into());
        }
        if let Some(failed) = self.sounding.take() {
            self.rolled_back = Some(failed.body);
        }
        self.sounding = self.previous.take();
        Ok(())
    }
}

impl State {
    fn pending_assignment(&self) -> Option<&Assignment> {
        std::iter::once(&self.assignment)
            .chain(self.voices.values())
            .find(|a| a.pending.is_some())
    }

    fn pending_assignment_mut(&mut self) -> Option<&mut Assignment> {
        std::iter::once(&mut self.assignment)
            .chain(self.voices.values_mut())
            .find(|a| a.pending.is_some())
    }

    fn original_assignment(&self, doc: &ProjectDocument) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| p.matches_assignment(doc, &p.owner().to_opaque_id()))
    }

    // Keep an explicitly submitted version across further typing, but never
    // let it transfer to a newly installed instrument at the same key.
    pub(super) fn observe_assignment(&mut self, doc: &ProjectDocument, kind: LiveEdit) {
        self.observe_owner(doc);
        self.fence_shared_owner(doc);
        self.observed_state = Some(doc.history_state());
        // A gain adjustment cannot clear a worker's Next Play diagnosis.
        let writable =
            self.shared.is_some() || self.plan.as_ref().is_some_and(|p| p.has_live_writer());
        let gain = kind == LiveEdit::Manual && writable;
        let gap = self.observed.checked_add(1) != Some(doc.revision());
        let program_change = (!gain && kind != LiveEdit::Stored) || gap;
        if program_change {
            self.assignment.last_program_change = doc.revision();
        }
        self.assignment.changed_dependencies = self.plan.as_ref().is_some_and(|plan| {
            plan.track_owner().is_none() && !plan.matches_assignment_dependencies(doc)
        });
        // The shared dependency check covers all owners, their marks and
        // the fixed writer layout. A peer body edit alone is independent.
        let changed = self
            .shared
            .as_ref()
            .and_then(|bank| bank.voices().next())
            .is_some_and(|voice| !voice.matches_assignment_dependencies(doc));
        for voice in self.voices.values_mut() {
            voice.changed_dependencies = changed;
        }
        if !self.voices.is_empty()
            && (matches!(kind, LiveEdit::Orchestra | LiveEdit::Compiled) || gap)
        {
            for target in doc.instrument_targets() {
                if let Some(voice) = self.voices.get_mut(&target.id) {
                    if voice.committed.as_ref().or(voice.launcher_startup.as_ref())
                        != target.text.as_ref()
                    {
                        voice.last_program_change = doc.revision();
                    }
                    voice.committed = target.text;
                }
            }
        }
        if let Some(assignment) = self.pending_assignment()
            && let Some(request) = &assignment.pending
            && ((self.shared.is_none() && !self.original_assignment(doc))
                || writable && assignment.changed_dependencies)
        {
            request.token.store(!request.revision, Ordering::Release);
            if let Some(index) = self
                .pending
                .iter()
                .position(|(kind, _)| *kind == LiveEdit::Orchestra)
            {
                self.pending.remove(index);
                if let Some(assignment) = self.pending_assignment_mut() {
                    assignment.pending = None;
                }
            }
        }
    }

    fn assignment_status(&self, doc: &ProjectDocument, id: &str, body: &str) -> Status {
        if self.fallback && self.document == doc.document_id() {
            return Status::NextPlay(
                "This pass is playing the prepared Score without live Orchestra support.".into(),
            );
        }
        if !self.active || self.document != doc.document_id() {
            return Status::Unavailable;
        }
        let shared = self.shared.as_ref().and_then(|bank| bank.select(id));
        let selected = match &shared {
            Some(voice) if voice.matches_assignment(doc, id) => {
                self.voices.get(id).map(|a| (a, voice.authored_body()))
            }
            _ => self
                .plan
                .as_ref()
                .filter(|p| p.matches_assignment(doc, id))
                .map(|p| (&self.assignment, p.authored_body())),
        };
        let Some((assignment, initial)) = selected.filter(|_| self.orchestra) else {
            return Status::NextPlay(
                "This instrument cannot be replaced in the running performance.".into(),
            );
        };
        if self.observed != doc.revision()
            || self.observed_state.as_ref() != Some(&doc.history_state())
        {
            return Status::NextPlay(
                "The performance has not observed this project revision.".into(),
            );
        }
        if self.owner.pending.is_some() || assignment.dispatch.pending() {
            return Status::Applying;
        }
        if self.owner.retired || assignment.dispatch.waiting() {
            return Status::NextPlay(
                "The original assignment is still retired. Play again.".into(),
            );
        }
        // The UI may have observed edits before the worker installed the
        // shared voice. Confirm the fixed layout even on that first revision.
        if shared
            .as_ref()
            .is_some_and(|voice| !voice.matches_assignment_dependencies(doc))
        {
            return Status::NextPlay("The running Clip program has different dependencies.".into());
        }
        assignment.status(initial, body)
    }

    fn enqueue_assignment(
        &mut self,
        doc: &ProjectDocument,
        id: &str,
        body: &str,
    ) -> Result<(), String> {
        if self.pending_assignment().is_some() || self.voices.values().any(|a| a.dispatch.pending())
        {
            return Err("An Orchestra request is already in progress.".into());
        }
        match self.assignment_status(doc, id, body) {
            Status::Modified | Status::Failed(_) => {}
            Status::NextPlay(reason) => return Err(reason),
            _ => return Err("No pending instrument change for this performance.".into()),
        }
        if self.pending.len() >= 8 {
            return Err("Too many pending Score changes.".into());
        }
        if !doc
            .instrument_targets()
            .iter()
            .any(|t| t.id == id && t.text.as_deref() == Some(body))
        {
            return Err("The committed instrument body changed. Review it before applying.".into());
        }
        let assignment = if self.shared.is_some() {
            self.voices
                .get_mut(id)
                .ok_or("Lost the selected Clip assignment.")?
        } else {
            &mut self.assignment
        };
        assignment.pending = Some(Request {
            revision: doc.revision(),
            token: Arc::new(AtomicU32::new(doc.revision())),
            body: body.into(),
        });
        assignment.failed = None;
        self.pending.push_back((LiveEdit::Orchestra, doc.clone()));
        Ok(())
    }

    fn finish_assignment(
        &mut self,
        revision: u32,
        token: &Arc<AtomicU32>,
        result: Result<(OrchestraApplied, u64), DeliveryError>,
        log: &Log,
    ) -> Result<(), String> {
        let plan = self.plan.clone();
        let assignment = self
            .pending_assignment_mut()
            .ok_or("Lost the pending Orchestra target.")?;
        let request = assignment
            .pending
            .take()
            .filter(|r| r.revision == revision && Arc::ptr_eq(&r.token, token))
            .ok_or("Lost the pending Orchestra request. Play again.")?;
        let body = request.body;
        let result = match result {
            Ok((receipt, base)) => {
                assignment.reconcile(base)?;
                let request = match receipt {
                    OrchestraApplied::Applied { request, .. } => {
                        if request <= base {
                            return Err("Invalid Orchestra receipt. Play again.".into());
                        }
                        assignment.previous = Some(match assignment.sounding.take() {
                            Some(previous) => previous,
                            None => Version {
                                request: 0,
                                body: assignment
                                    .launcher_startup
                                    .as_deref()
                                    .or_else(|| plan.as_ref().map(|p| p.authored_body()))
                                    .ok_or("Lost the initial Orchestra definition.")?
                                    .into(),
                            },
                        });
                        request
                    }
                    OrchestraApplied::Unchanged => base,
                };
                if assignment.rolled_back.as_ref() == Some(&body) {
                    assignment.rolled_back = None;
                }
                assignment.sounding = Some(Version { request, body });
                Ok(receipt)
            }
            Err(error) => {
                if matches!(error, DeliveryError::Unsupported) {
                    assignment.unsupported = Some((revision, error.to_string()));
                } else if !matches!(error, DeliveryError::Unresolved(_))
                    && assignment
                        .unsupported
                        .as_ref()
                        .is_none_or(|(rev, _)| *rev != revision)
                {
                    assignment.failed = Some((body, error.to_string()));
                }
                Err(error)
            }
        };
        self.complete_orchestra(log, revision, result)
            .inspect_err(|_| self.active = false)
    }
}

impl Schedule {
    pub(in crate::engine::server) fn cancel_publications(&self) {
        if let Ok(mut state) = self.lock() {
            state.cancel_track();
            state.cancel_owner();
            for voice in state.voices.values_mut() {
                voice.dispatch.cancel();
            }
            if let Some(request) = state.pending_assignment().and_then(|a| a.pending.as_ref()) {
                request.token.store(!request.revision, Ordering::Release);
            }
        }
    }

    pub(super) fn publish_assignment(
        &self,
        session: &mut EngineSession,
        doc: &ProjectDocument,
        score: &ScheduledScore,
        cancelled: &AtomicBool,
        reporting: &Reporting<'_>,
    ) -> Result<(), String> {
        let (token, plan, metering) = {
            let state = self.lock()?;
            let pending = state
                .assignment
                .pending
                .as_ref()
                .ok_or("Lost the queued Orchestra request.")?;
            (
                pending.token.clone(),
                state
                    .plan
                    .clone()
                    .ok_or("Lost the active Orchestra plan.")?,
                state.metering,
            )
        };
        let revision = doc.revision();
        let current =
            || !cancelled.load(Ordering::Acquire) && token.load(Ordering::Acquire) == revision;
        if !current() {
            // The worker has already popped this request. Until it releases
            // its token, no subsequent request can enter the queue.
            self.lock()?.assignment.pending = None;
            return Ok(());
        }
        // A fixed-program change waits for replay. A bad body alone can be
        // corrected here. Recheck against the Score *after* preceding moves.
        let candidate = plan.prepare_replacement(doc, metering);
        let incompatible = match &candidate {
            Ok(next) => plan.check_replacement(next, score).err(),
            Err(_) => plan.note_move_score(doc).err(),
        };
        if !current() {
            self.lock()?.assignment.pending = None;
            return Ok(());
        }
        self.check_health()?;
        reporting.check_health()?;
        if let Some(reason) = incompatible {
            let mut state = self.lock()?;
            state.assignment.unsupported = Some((revision, reason.to_string()));
            return state.finish_assignment(
                revision,
                &token,
                Err(DeliveryError::InvalidInput(reason.to_string())),
                reporting.log,
            );
        }
        let result = candidate
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|candidate| session.replace_orchestra_with_base(candidate, token.clone()));
        self.lock()?
            .finish_assignment(revision, &token, result, reporting.log)
    }
}

impl Player {
    fn assignment_schedule(&self) -> Option<&Schedule> {
        if self.clips_active() {
            // A held Clip need not have a participating Score playhead.
            self.clips_status()?.state.as_ref()?;
            let run = self
                .server
                .as_ref()
                .filter(|run| run.accepts_publication())?;
            return run
                .schedule
                .as_ref()
                .filter(|s| s.lock().is_ok_and(|state| state.shared.is_some()));
        }
        self.publication_run()?.schedule.as_ref()
    }

    pub(in crate::engine) fn observe_orchestra_edit(&self, doc: &ProjectDocument) -> bool {
        let preparing = self.clips_status().is_some_and(|s| s.state.is_none());
        let schedule = if preparing {
            self.server
                .as_ref()
                .filter(|run| run.accepts_publication())
                .and_then(|run| run.schedule.as_ref())
        } else {
            self.assignment_schedule()
        };
        let Some(schedule) = schedule else {
            return false;
        };
        schedule.catch_up(doc, LiveEdit::Orchestra);
        let Ok(state) = schedule.lock() else {
            return false;
        };
        if state.document != doc.document_id()
            || state.observed != doc.revision()
            || state.observed_state.as_ref() != Some(&doc.history_state())
        {
            return false;
        }
        if preparing && state.shared.is_none() {
            return !state.input_only
                && !state.voices.is_empty()
                && state.voices.values().all(|a| a.committed.is_some());
        }
        if let Some(bank) = &state.shared {
            return state.active
                && state.orchestra
                && bank
                    .voices()
                    .next()
                    .is_some_and(|v| v.matches_assignment_dependencies(doc));
        }
        state.active
            && state.orchestra
            && !state.assignment.changed_dependencies
            && state.original_assignment(doc)
    }

    pub(crate) fn orchestra_apply_run(&self) -> Option<Arc<AtomicBool>> {
        let state = self.assignment_schedule()?.lock().ok()?;
        if !state.active
            || !state.orchestra
            || (state.shared.is_none() && state.plan.is_none())
            || state
                .plan
                .as_ref()
                .is_some_and(|p| p.track_owner().is_some())
        {
            return None;
        }
        Some(self.server.as_ref()?.token())
    }

    // Undo can return to the startup savepoint after a successful Apply,
    // and a late rollback can change the answer without any project edit.
    // Keep this independent of other compiled and routing obligations.
    pub(in crate::engine) fn shared_body_waiting(&self) -> bool {
        if !self.clips_active() {
            return false;
        }
        let Some(schedule) = self.server.as_ref().and_then(|run| run.schedule.as_ref()) else {
            return false;
        };
        let Ok(state) = schedule.lock() else {
            return true;
        };
        state.voices.values().any(Assignment::waiting)
    }

    pub(crate) fn orchestra_apply_busy(&self) -> bool {
        self.assignment_schedule()
            .and_then(|s| s.lock().ok())
            .is_some_and(|s| {
                s.pending_assignment().is_some() || s.voices.values().any(|a| a.dispatch.pending())
            })
    }

    pub(crate) fn orchestra_apply_status(
        &self,
        doc: &ProjectDocument,
        id: &str,
        body: &str,
    ) -> Status {
        if !self.active() {
            return Status::Unavailable;
        }
        let Some(schedule) = self.assignment_schedule() else {
            // A transport snapshot or an elected, ready input-only pass
            // establishes playback. Input readiness alone can precede voice
            // admission, so a preparing launcher remains unavailable.
            let running = match self.clips_status() {
                Some(clips) => {
                    clips.document == doc.document_id()
                        && self.server.as_ref().is_some_and(|run| {
                            run.accepts_publication()
                                && (clips.state.is_some()
                                    || clips.input.ready()
                                        && run.schedule.as_ref().is_some_and(|queue| {
                                            queue.lock().is_ok_and(|s| s.input_only)
                                        }))
                        })
                }
                None => self.position.is_some(),
            };
            if !running {
                return Status::Unavailable;
            }
            return Status::NextPlay(
                "Apply requires a compatible Score or Clip performance.".into(),
            );
        };
        match schedule.lock() {
            Ok(state) => state.assignment_status(doc, id, body),
            Err(_) => Status::Unavailable,
        }
    }

    pub(crate) fn apply_orchestra(
        &mut self,
        doc: &ProjectDocument,
        id: &str,
        body: &str,
        pass: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        if self
            .orchestra_apply_run()
            .is_none_or(|run| !Arc::ptr_eq(&run, pass))
        {
            return Err("The performance changed. Review the instrument before applying.".into());
        }
        let mut state = self
            .assignment_schedule()
            .ok_or("The performance is no longer playing.")?
            .lock()?;
        state.enqueue_assignment(doc, id, body)?;
        notice(
            &self.log,
            format!("Orchestra requested project revision {}", doc.revision()),
        );
        drop(state);
        self.refresh_messages();
        Ok(())
    }
}

#[cfg(test)]
impl Player {
    /// Simulate a subsequent status poll confirming the startup definition.
    pub(crate) fn rollback_test_assignment(&self) {
        let mut state = self.assignment_schedule().unwrap().lock().unwrap();
        if state.shared.is_some() {
            assert_eq!(state.voices.len(), 1);
            state
                .voices
                .values_mut()
                .next()
                .unwrap()
                .reconcile(0)
                .unwrap();
        } else {
            state.assignment.reconcile(0).unwrap();
        }
    }

    /// Simulate the scheduled worker taking one assignment from the FIFO.
    pub(crate) fn finish_test_assignment(&mut self, result: Result<u64, &str>) {
        let mut state = self.assignment_schedule().unwrap().lock().unwrap();
        let (edit, doc) = state.next_publication(false).unwrap();
        assert_eq!(edit, LiveEdit::Orchestra);
        let assignment = state.pending_assignment().unwrap();
        let token = assignment.pending.as_ref().unwrap().token.clone();
        let base = assignment.sounding.as_ref().map_or(0, |v| v.request);
        let receipt = result
            .map(|request| {
                (
                    OrchestraApplied::Applied {
                        request,
                        revision: request,
                        frame: 1,
                        order: 1,
                    },
                    base,
                )
            })
            .map_err(|error| DeliveryError::Rejected(error.into()));
        state
            .finish_assignment(doc.revision(), &token, receipt, &self.log)
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{InstrumentEdit, ProjectEdit, ProjectOperation};

    const XML: &str = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");

    fn start() -> (Player, ProjectDocument, String, String) {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(XML, "scheduled.blue", "study").ok);
        let target = doc.instrument_targets().remove(0);
        let mut player = Player::default();
        player.install_test_schedule(&doc, true);
        (player, doc, target.id, target.text.unwrap())
    }

    #[test]
    fn a_declined_schedule_reports_next_play_only_for_its_running_fallback() {
        let (mut player, doc, id, body) = start();
        let plan = doc.prepare_live_orchestra().unwrap();
        let schedule = Schedule::new(doc.document_id(), doc.revision(), false, Some(plan));
        player.server.as_mut().unwrap().schedule = Some(schedule.clone());
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Unavailable
        );
        schedule.fallback_to_prepared().unwrap();
        assert!(matches!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::NextPlay(_)
        ));
        assert!(player.orchestra_apply_run().is_none());
        player.stop();
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Unavailable
        );
    }

    fn edit(
        player: &mut Player,
        doc: &mut ProjectDocument,
        id: &str,
        text: &str,
    ) -> blue_data::project::ProjectChange {
        let patch = doc.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: id.into(),
                    text: text.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Orchestra));
        assert_eq!(
            player.reconcile(Some((doc, LiveEdit::Orchestra))),
            Some(crate::engine::live::ORCHESTRA_PENDING)
        );
        change
    }

    fn queue(player: &Player, doc: &ProjectDocument, id: &str, body: &str) -> Arc<AtomicU32> {
        let mut state = player.assignment_schedule().unwrap().lock().unwrap();
        state.enqueue_assignment(doc, id, body).unwrap();
        state.assignment.pending.as_ref().unwrap().token.clone()
    }

    fn retitle(
        player: &mut Player,
        doc: &mut ProjectDocument,
    ) -> blue_data::project::ProjectChange {
        let patch = doc.patch(
            None,
            ProjectEdit {
                title: Some("Renamed".into()),
                ..Default::default()
            },
        );
        let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Stored));
        player.reconcile(Some((doc, LiveEdit::Stored)));
        change
    }

    #[test]
    fn fixed_builder_controls_override_loaded_and_applying_until_undo() {
        use blue_data::project::{ArrangementEdit, BsbEdit};
        let xml = include_str!("../../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
            .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
            .replace("blueMixerOut aTone, aTone", "outs aTone, aTone")
            .replace("<automationAllowed>true</automationAllowed>", "<automationAllowed>false</automationAllowed>")
            .replace(r#"<parameterList><parameter name="gain" uniqueId="voice-gain" min="0" max="1" value="0.5" bdresolution="-1"/></parameterList>"#, "");
        for applying in [false, true] {
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(&xml, "builder.blue", "builder").ok);
            let mut player = Player::default();
            player.install_test_schedule(&doc, true);
            let target = doc.instrument_targets().remove(0);
            let id = target.id;
            let mut body = target.text.unwrap();
            if applying {
                body = body.replace("p4\n", "p4 + 12\n");
                edit(&mut player, &mut doc, &id, &body);
                queue(&player, &doc, &id, &body);
            }
            let initial = if applying {
                Status::Applying
            } else {
                Status::Loaded
            };
            assert_eq!(player.orchestra_apply_status(&doc, &id, &body), initial);
            let widget = doc.bsb_interface(&id).unwrap().widgets.remove(0).id;
            let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
                target: id.clone(),
                edit: BsbEdit::SetValue {
                    widget,
                    value: 0.25,
                },
            });
            let value = doc
                .submit(ProjectOperation::Arrangement(patch))
                .unwrap()
                .unwrap();
            player.reconcile(Some((&doc, value.inverse.live_edit().unwrap())));
            assert!(matches!(
                player.orchestra_apply_status(&doc, &id, &body),
                Status::NextPlay(_)
            ));
            let title = retitle(&mut player, &mut doc);
            assert!(matches!(
                player.orchestra_apply_status(&doc, &id, &body),
                Status::NextPlay(_)
            ));
            for inverse in [&title.inverse, &value.inverse] {
                let undone = doc.replay(inverse).unwrap();
                player.reconcile(Some((&doc, undone.inverse.live_edit().unwrap())));
            }
            assert_eq!(player.orchestra_apply_status(&doc, &id, &body), initial);
        }
    }

    #[test]
    fn a_silent_title_edit_keeps_the_workers_dependency_diagnostic() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let schedule = player.assignment_schedule().unwrap().clone();
        schedule.lock().unwrap().assignment.unsupported =
            Some((doc.revision(), "Score changed".into()));
        retitle(&mut player, &mut doc);
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::NextPlay("Score changed".into())
        );
    }

    #[test]
    fn rollback_does_not_erase_a_later_refusal() {
        let (mut player, mut doc, id, initial) = start();
        let b = initial.replace("p4\n", "p4 + 12\n");
        let c = initial.replace("p4\n", "p4 + 24\n");
        edit(&mut player, &mut doc, &id, &b);
        queue(&player, &doc, &id, &b);
        player.finish_test_assignment(Ok(1));
        edit(&mut player, &mut doc, &id, &c);
        queue(&player, &doc, &id, &c);
        player.finish_test_assignment(Err("refused C"));
        player.rollback_test_assignment();
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::Loaded
        );
        assert!(matches!(
            player.orchestra_apply_status(&doc, &id, &b),
            Status::Failed(_)
        ));
        assert!(
            matches!(player.orchestra_apply_status(&doc, &id, &c), Status::Failed(reason) if reason.contains("refused C"))
        );
        queue(&player, &doc, &id, &c);
        player.finish_test_assignment(Ok(3));
        assert_eq!(player.orchestra_apply_status(&doc, &id, &c), Status::Loaded);
    }

    #[test]
    fn assignment_admission_is_pinned_to_the_history_branch() {
        let (mut player, mut doc, id, initial) = start();
        let mut fork = doc.clone();
        let body = initial.replace("p4\n", "p4 + 12\n");
        let unseen = initial.replace("p4\n", "p4 + 24\n");
        edit(&mut player, &mut doc, &id, &body);
        assert!(!player.new_notice);
        assert!(!player.has_output_notice());
        let mut other = Player::default();
        other.install_test_schedule(&fork, true);
        edit(&mut other, &mut fork, &id, &unseen);
        assert_eq!(doc.revision(), fork.revision());
        let schedule = player.assignment_schedule().unwrap().clone();
        assert!(
            schedule
                .lock()
                .unwrap()
                .enqueue_assignment(&fork, &id, &unseen)
                .is_err()
        );
        queue(&player, &doc, &id, &body);
        player.finish_test_assignment(Err("refused body"));
        assert!(schedule.take_notice());
        assert!(player.test_log().contains("refused body"));
    }

    #[test]
    fn ordinary_edits_and_history_never_authorize_the_worker() {
        let (mut player, mut doc, id, initial) = start();
        let revised = initial.replace("p4\n", "p4 + 12\n");
        let change = edit(&mut player, &mut doc, &id, &revised);
        let undo = doc.replay(&change.inverse).unwrap();
        player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::Loaded
        );
        let redo = doc.replay(&undo.inverse).unwrap();
        player.reconcile(Some((&doc, redo.inverse.live_edit().unwrap())));
        assert_eq!(player.test_pending_edits(), 0);
        let schedule = player.assignment_schedule().unwrap().clone();
        assert!(
            schedule
                .submit(&doc, LiveEdit::Orchestra, &player.log)
                .is_err()
        );
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &revised),
            Status::Modified
        );
        queue(&player, &doc, &id, &revised);
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &revised),
            Status::Applying
        );
        assert!(
            schedule
                .lock()
                .unwrap()
                .enqueue_assignment(&doc, &id, &revised)
                .is_err()
        );
        assert_eq!(player.test_pending_edits(), 1);
        let undone = doc.replay(&redo.inverse).unwrap();
        player.reconcile(Some((&doc, undone.inverse.live_edit().unwrap())));
        assert!(player.orchestra_apply_busy());
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::Applying
        );
        player.finish_test_assignment(Ok(1));
        assert!(!player.orchestra_apply_busy());
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::Modified
        );
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &revised),
            Status::Loaded
        );
        assert_eq!(player.test_pending_edits(), 0);
    }

    #[test]
    fn rejected_versions_can_be_retried_and_initialization_can_restore_startup() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let first = queue(&player, &doc, &id, &body);
        player.finish_test_assignment(Err("bad program"));
        assert!(
            matches!(player.orchestra_apply_status(&doc, &id, &body), Status::Failed(reason) if reason.contains("bad program"))
        );
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, "corrected"),
            Status::Modified
        );
        let next = queue(&player, &doc, &id, &body);
        assert_ne!(Arc::as_ptr(&first), Arc::as_ptr(&next));
        assert_eq!(next.load(Ordering::Acquire), doc.revision());
        player.finish_test_assignment(Ok(2));
        let schedule = player.assignment_schedule().unwrap().clone();
        schedule.lock().unwrap().assignment.reconcile(0).unwrap();
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::Loaded
        );
        assert!(matches!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Failed(_)
        ));
        assert!(schedule.lock().unwrap().assignment.reconcile(2).is_err());
    }

    #[test]
    fn unchanged_can_observe_rollback_before_the_next_snapshot() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        queue(&player, &doc, &id, &body);
        player.finish_test_assignment(Ok(1));
        let alias = format!("{initial}\n");
        edit(&mut player, &mut doc, &id, &alias);
        let token = queue(&player, &doc, &id, &alias);
        let mut state = player.assignment_schedule().unwrap().lock().unwrap();
        state.pending.pop_front().unwrap();
        state
            .finish_assignment(
                doc.revision(),
                &token,
                Ok((OrchestraApplied::Unchanged, 0)),
                &player.log,
            )
            .unwrap();
        assert_eq!(state.assignment_status(&doc, &id, &alias), Status::Loaded);
        assert_eq!(state.assignment.sounding.as_ref().unwrap().request, 0);
        assert!(state.assignment.previous.is_none());
    }

    #[test]
    fn stopping_fences_the_worker_even_if_the_engine_adopts_a_late_request() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let schedule = player.assignment_schedule().unwrap().clone();
        let pass = player.orchestra_apply_run().unwrap();
        let token = queue(&player, &doc, &id, &body);
        schedule.lock().unwrap().pending.pop_front().unwrap();
        player.stop();
        assert!(pass.load(Ordering::Acquire));
        assert_ne!(token.load(Ordering::Acquire), doc.revision());
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Unavailable
        );
        player.install_test_schedule(&doc, true);
        assert!(!Arc::ptr_eq(&pass, &player.orchestra_apply_run().unwrap()));
        let adopted = OrchestraApplied::Applied {
            request: 1,
            revision: 1,
            frame: 1,
            order: 1,
        };
        schedule
            .lock()
            .unwrap()
            .finish_assignment(doc.revision(), &token, Ok((adopted, 0)), &Log::default())
            .unwrap();
        assert_eq!(
            schedule
                .lock()
                .unwrap()
                .assignment
                .sounding
                .as_ref()
                .unwrap()
                .request,
            1
        );
        assert_eq!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::Loaded
        );
        assert_eq!(player.test_pending_edits(), 0);
    }

    #[test]
    fn unsupported_pass_and_replacement_cannot_claim_the_admitted_body() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let token = queue(&player, &doc, &id, &body);
        let old_revision = doc.revision();
        let patch =
            doc.arrangement_patch(blue_data::project::ArrangementEdit::ReplaceWithGeneric {
                target: id.clone(),
            });
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, LiveEdit::Compiled)));
        assert_ne!(token.load(Ordering::Acquire), old_revision);
        assert_eq!(player.test_pending_edits(), 0);
        assert!(matches!(
            player.orchestra_apply_status(&doc, &id, &body),
            Status::NextPlay(_)
        ));
        player.set_test_pass(0.5);
        assert!(player.orchestra_apply_run().is_none());
        assert!(matches!(
            player.orchestra_apply_status(&doc, &id, &initial),
            Status::NextPlay(_)
        ));
    }

    #[test]
    fn lost_confirmation_retires_the_schedule_without_retrying() {
        let (mut player, mut doc, id, initial) = start();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let token = queue(&player, &doc, &id, &body);
        let mut state = player.assignment_schedule().unwrap().lock().unwrap();
        state.pending.pop_front().unwrap();
        let unknown = DeliveryError::Unresolved(EngineError::Timeout("publish"));
        assert!(
            state
                .finish_assignment(doc.revision(), &token, Err(unknown), &player.log)
                .is_err()
        );
        assert!(!state.active);
        assert!(state.enqueue_assignment(&doc, &id, &body).is_err());
        assert!(state.pending.is_empty());
    }

    #[test]
    fn apply_uses_the_move_fifo_and_only_the_observed_committed_snapshot() {
        let (mut player, mut doc, id, initial) = start();
        let old = doc.clone();
        let body = initial.replace("p4\n", "p4 + 12\n");
        edit(&mut player, &mut doc, &id, &body);
        let schedule = player.assignment_schedule().unwrap().clone();
        {
            let mut state = schedule.lock().unwrap();
            assert!(state.enqueue_assignment(&old, &id, &body).is_err());
            assert!(state.enqueue_assignment(&doc, "other", &body).is_err());
            assert!(state.enqueue_assignment(&doc, &id, "uncommitted").is_err());
        }
        let roll = doc.piano_roll_targets()[0].id.clone();
        let note = doc.piano_roll(&roll).unwrap().notes[1].clone();
        for beat in 10..18 {
            let patch = doc.piano_roll_patch(
                roll.clone(),
                blue_data::project::PianoRollEdit::MoveNote {
                    index: 1,
                    start: f64::from(beat),
                    octave: note.octave,
                    scale_degree: note.scale_degree,
                },
            );
            let change = doc
                .submit(ProjectOperation::PianoRoll(patch))
                .unwrap()
                .unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        }
        let mut state = schedule.lock().unwrap();
        assert_eq!(state.pending.len(), 8);
        assert!(state.enqueue_assignment(&doc, &id, &body).is_err());
        state.next_publication(false).unwrap();
        state.enqueue_assignment(&doc, &id, &body).unwrap();
        assert!(state.next_publication(true).is_none());
        assert_eq!(state.pending.len(), 8);
        for _ in 0..6 {
            assert_eq!(
                state.next_publication(false).unwrap().0,
                LiveEdit::ScheduledNoteMove
            );
        }
        let (kind, moved) = state.next_publication(false).unwrap();
        assert_eq!(kind, LiveEdit::ScheduledNoteMove);
        assert!(state.next_publication(true).is_none());
        let (kind, snapshot) = state.next_publication(false).unwrap();
        assert_eq!(kind, LiveEdit::Orchestra);
        assert_eq!(snapshot.revision(), moved.revision());
        let plan = state.plan.as_ref().unwrap();
        let score = plan.note_move_score(&moved).unwrap();
        let candidate = snapshot.prepare_live_orchestra().unwrap();
        plan.check_replacement(&candidate, &score).unwrap();
        assert!(candidate.matches_note_move_body(&score));
    }
}
