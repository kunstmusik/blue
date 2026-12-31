//! Coordinate Clips, Score, audition and edit handoff on the owning Player.
#[cfg(test)]
use super::worker::Report;
use super::*;

impl Player {
    pub(crate) fn transport_pending(&self) -> bool {
        let Some(run) = self.server.as_ref() else {
            return false;
        };
        run.launcher
            .as_ref()
            .is_some_and(|handle| handle.transport_request.is_some())
            || run
                .pause
                .as_ref()
                .is_some_and(|pause| pause.latest.pending.is_some())
    }

    pub(crate) fn audition_yield_fence(&self) -> Option<(u64, u64)> {
        // A parked observation can predate a Score or Scene start queued by the UI.
        if self.pending.is_some() || self.transport_pending() {
            return None;
        }
        self.clips_status()?.audition_fence()
    }

    pub(crate) fn request_audition_yield(
        &mut self,
        fence: (u64, u64),
    ) -> Result<(Arc<AtomicBool>, Receiver<bool>), String> {
        if self.audition_yield_fence() != Some(fence) {
            return Err(AUDITION_BUSY.into());
        }
        let run = self.server.as_ref().ok_or(AUDITION_BUSY)?;
        let launcher = run.launcher.as_ref().ok_or(AUDITION_BUSY)?;
        launcher.check_health()?;
        if let Some(live) = &self.live {
            live.queue().check()?;
        }
        let token = Arc::new(AtomicBool::new(false));
        let (reply, response) = sync_channel(1);
        launcher
            .requests
            .try_send(Job {
                initial: false,
                targets: None,
                recall: None,
                observed_run: fence.1,
                id: next_run(),
                command: LauncherCommand::YieldAudition {
                    token: token.clone(),
                    reply,
                },
            })
            .map_err(|_| AUDITION_BUSY.to_owned())?;
        self.pending = Some(token.clone());
        self.audition_restore = Some(token.clone());
        if let Some(worker) = &run.worker {
            worker.thread().unpark();
        }
        Ok((token, response))
    }

    pub(crate) fn finish_audition_yield(
        &mut self,
        token: &Arc<AtomicBool>,
        accepted: bool,
    ) -> bool {
        if !self.is_preparing(token) || !self.owns_audition_restore(token) {
            return false;
        }
        if !accepted {
            self.pending = None;
            self.audition_restore = None;
            return true;
        }
        self.server = None;
        self.live = None;
        self.score = None;
        self.monitor = None;
        self.position = None;
        self.finished_with_progress = false;
        self.failed = false;
        self.reset_messages();
        self.outcome = Some("Generating CSD…".into());
        true
    }

    pub(in crate::engine) fn accept_input_revision(
        &mut self,
        document: &ProjectDocument,
        kind: blue_data::project::LiveEdit,
    ) -> bool {
        let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) else {
            return false;
        };
        let status = &mut handle.latest;
        // Media runs have no managed input. Send even Blue Live edits
        // through normal graph reconciliation instead of advancing only input.
        if handle.audio_bin {
            return false;
        }
        if !status.ordinary
            && status.input.ready()
            && status.document == document.document_id()
            && status.revision.checked_add(1) == Some(document.revision())
        {
            status.input.follow_edit(document, kind);
            status.revision = document.revision();
            true
        } else {
            false
        }
    }

    /// An input edit advances a running session's document without replacing
    /// its startup, so the startup's meter layout still describes it.
    pub(in crate::engine) fn launcher_keeps_meters(
        &self,
        started: u32,
        document: &str,
        revision: u32,
    ) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| {
                handle.started == started
                    && !handle.latest.ordinary
                    && handle.latest.document == document
                    && handle.latest.revision == revision
            })
    }

    pub(in crate::engine) fn take_live_input_ready(
        &mut self,
    ) -> Option<(LiveReady, Option<Unheard>)> {
        self.server.as_mut()?.launcher.as_mut()?.take_live_ready()
    }

    pub(in crate::engine) fn holds_live_edits(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(Handle::holds_edits)
    }

    pub(in crate::engine) fn drop_held_live_edits(&mut self) -> bool {
        self.server
            .as_mut()
            .and_then(|run| run.launcher.as_mut())
            .is_some_and(Handle::drop_held_edits)
    }

    pub(in crate::engine) fn has_clip_refresher(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
            .is_some_and(ClipRefresher::has_base)
    }

    pub(in crate::engine) fn queue_clip_refresh(&self, document: &ProjectDocument) -> bool {
        let Some(refresher) = self
            .server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
        else {
            return false;
        };
        if !refresher.has_base() {
            return false;
        }
        refresher.enqueue(document);
        true
    }

    pub(in crate::engine) fn refresh_restored_clips(&self, document: &ProjectDocument) {
        if let Some(refresher) = self
            .server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
            // An incompatible layout can trigger a refusal before the
            // first eligible withdrawal. Include in-flight requests too.
            && refresher.requested() != 0
        {
            refresher.enqueue(document);
        }
    }

    pub(in crate::engine) fn clips_waiting(&self) -> bool {
        self.clips_status()
            .is_some_and(|status| status.clips_waiting)
    }

    pub(in crate::engine) fn take_clip_notice_update(
        &mut self,
    ) -> Option<(Option<String>, bool, bool)> {
        let handle = self.server.as_mut()?.launcher.as_mut()?;
        let notice = handle.latest.clip_notice.clone();
        let waiting = handle.latest.clips_waiting;
        if notice == handle.last_clip_notice && waiting == handle.last_clips_waiting {
            return None;
        }
        let was_waiting = handle.last_clips_waiting;
        handle.last_clip_notice = notice.clone();
        handle.last_clips_waiting = waiting;
        Some((notice, waiting, was_waiting))
    }

    /// Stand for a session that is still compiling.
    #[cfg(test)]
    pub(crate) fn set_test_compiling(&mut self) {
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            handle.compiling.store(true, Ordering::Release);
        }
    }

    pub(in crate::engine) fn advance_live_input_revision(
        &mut self,
        document: &ProjectDocument,
        deferred: StartupEdit,
    ) {
        // A Score pass keeps its own controls until the launcher publishes
        // the graph that replaces them.
        let waiting = self.live.as_ref().is_none_or(|live| !live.live_input);
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            if waiting
                && !handle.audio_bin
                && !handle.latest.ordinary
                && let Ok(mut unheard) = handle.unheard.lock()
            {
                let deferred = match unheard.take() {
                    Some((_, earlier)) if deferred != StartupEdit::Current => earlier.max(deferred),
                    _ => deferred,
                };
                *unheard = Some((Box::new(document.clone()), deferred));
            }
            handle.latest.input.advance_revision(document);
            handle.latest.revision = document.revision();
        }
    }

    pub(crate) fn start_clips(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        first: LauncherCommand,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        let owner = (cwd, host, launch_jar);
        let keep = matches!(
            first,
            LauncherCommand::PlayScore | LauncherCommand::Scene { .. }
        ) && !document.has_audio_bins()
            && crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        self.start_session(document, owner, (first, None), false, keep, cx)
    }

    pub(crate) fn start_mode_audio(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        self.start_session(
            document,
            (cwd, host, launch_jar),
            (LauncherCommand::Power, None),
            false,
            true,
            cx,
        )
    }

    fn start_session(
        &mut self,
        document: ProjectDocument,
        (cwd, host, launch_jar): (Option<&Path>, blue_host::Options, Option<&Path>),
        first: (LauncherCommand, Option<Arc<Recall>>),
        for_play: bool,
        keep: bool,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        if self.active() {
            return Err("Stop the current performance before starting a new Clip owner.".into());
        }
        self.audition_restore = None;
        self.failed = false;
        self.reset_messages();
        let left_out = crate::script_permission::clips_left_out(&document, &host, launch_jar, cx);
        let startup = Startup {
            runtime: Runtime::capture(crate::settings::runtime_preferences(cx)),
            metering: crate::project::metering_requested(&document),
            document,
            directory: cwd.map(Path::to_owned),
            host,
            for_play,
            ordinary: None,
            log: self.log.clone(),
            #[cfg(test)]
            capture_path: self.test_capture_path.clone(),
        };
        let compiled = Compiled::new(
            startup.document.document_id(),
            &startup.document.history_state(),
            startup.directory.as_deref(),
        );
        let document = startup.document.clone();
        let (mut run, first_id) = startup
            .start_with_recall(first, self.generation.clone(), keep)
            .map_err(|error| error.to_string())?;
        if let Some(handle) = &mut run.launcher {
            handle.left_out = left_out;
        }
        self.compiled = Some(compiled);
        self.keep_transport(&document);
        self.server = Some(run);
        self.monitor_run(cx);
        cx.notify();
        Ok(first_id)
    }

    /// Replace a session that the project has moved on from with one of the
    /// current project, then give it `command`. Project Audio stays on.
    /// Returns the new run and the command's request.
    pub(crate) fn restart_clips(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        (command, recall): (LauncherCommand, Option<Arc<Recall>>),
        cx: &mut Context<Self>,
    ) -> Result<(u64, u64), String> {
        // Admission includes file validation on the next worker. Do not
        // tear down an unrelated run to attempt it.
        if document.has_audio_bins()
            || self
                .server
                .as_ref()
                .and_then(|r| r.launcher.as_ref())
                .is_some_and(|h| h.audio_bin)
        {
            return Err("Stop the current performance before changing audio bin sessions.".into());
        }
        let powered = self.clips_status().is_some_and(|status| status.powered);
        let mode_owned = self
            .clips_status()
            .is_some_and(|s| s.mode_hold.get().is_some());
        let keep =
            mode_owned && crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        let powered = powered && (!mode_owned || keep);
        self.stop();
        // Only a joining Score can be unpowered here, and Power would power it.
        let first = if powered {
            LauncherCommand::Power
        } else {
            command.clone()
        };
        let for_play = matches!(command, LauncherCommand::PlayScore);
        let owner = (cwd, host, launch_jar);
        let recall = if for_play {
            Some(recall.unwrap_or_else(|| Recall::new(Arc::new(|| true))))
        } else {
            recall
        };
        let first_recall = if powered { None } else { recall.clone() };
        let mut request =
            self.start_session(document, owner, (first, first_recall), for_play, keep, cx)?;
        let handle = (self.server.as_mut())
            .and_then(|run| run.launcher.as_mut())
            .ok_or("There is no Clip performance.")?;
        if powered {
            // The worker takes it as soon as the new session is up.
            request = next_run();
            let job = Job {
                initial: false,
                targets: None,
                recall: recall.clone(),
                id: request,
                command,
                observed_run: 0,
            };
            handle.check_health()?;
            (handle.requests.try_send(job))
                .map_err(|_| "The Clip performance could not be restarted.")?;
            handle.transport_request = Some(request);
        }
        if for_play && let Some(recall) = recall {
            handle.for_play = Some(PendingPlay {
                run: handle.latest.run,
                request,
                recall,
            });
        }
        Ok((handle.latest.run, request))
    }

    /// The run whose Score turned out unable to share it, once, unless Stop
    /// or the client has given the Play up.
    pub(crate) fn take_refused_score(&mut self) -> Option<(u64, crate::engine::Gate)> {
        let handle = self.server.as_mut()?.launcher.as_mut()?;
        handle.take_fallback()
    }

    pub(crate) fn score_refusal_pending_for(&self, run: u64, request: u64) -> bool {
        self.server
            .as_ref()
            .and_then(|server| server.launcher.as_ref())
            .is_some_and(|handle| {
                handle.latest.run == run
                    && handle.latest.score_refused.is_some()
                    && handle
                        .for_play
                        .as_ref()
                        .is_some_and(|play| play.run == run && play.request == request)
            })
    }

    /// Whether that refusal still waits to be acted on.
    pub(crate) fn score_refusal_pending(&self) -> bool {
        (self.server.as_ref())
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|h| h.for_play.is_some() && h.latest.score_refused.is_some())
    }

    /// What the worker publishes, all at once, when the Score cannot share.
    #[cfg(test)]
    pub(crate) fn publish_test_refusal(&mut self, reason: &str, document: &ProjectDocument) {
        let handle = self.server.as_mut().and_then(|s| s.launcher.as_mut());
        let Some(handle) = handle else { return };
        let request = handle.transport_request.expect("a Play on its way");
        let (parked, _, published) = test_handle(document, false, false, 48_000., 64, vec![]);
        let mut status = handle.latest.clone();
        status.state = parked.latest.state.clone();
        status.input = published.lock().unwrap().input.clone();
        status.score_refused = Some(reason.into());
        status.results = vec![Report::failed(request, reason.into()).result];
        *handle.published.lock().unwrap() = status;
    }

    #[cfg(test)]
    pub(crate) fn refuse_test_score(&mut self, reason: &str) {
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            handle.latest.score_refused = Some(reason.into());
            if let Some(play) = &handle.for_play {
                handle.latest.results = vec![Report::failed(play.request, reason.into()).result];
            }
            if let Ok(mut published) = handle.published.lock() {
                published.score_refused = Some(reason.into());
                published.results.clone_from(&handle.latest.results);
            }
        }
    }

    /// End a session or pending preparation that is still running scripts of a
    /// kind that has just been taken back.
    pub(crate) fn end_revoked(&mut self, revoked: [bool; 4]) -> bool {
        let pending_uses = self.pending.is_some()
            && crate::script_permission::overlaps_revoked(self.pending_runs, revoked);
        let launcher_uses = (self.server.as_ref())
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| {
                !handle.ran.load(Ordering::Acquire)
                    && crate::script_permission::overlaps_revoked(handle.runs, revoked)
            });
        let mut apply_uses = false;
        self.machine_apply_cancels.retain(|(_, cancel, runs)| {
            if crate::script_permission::overlaps_revoked(*runs, revoked) {
                cancel.store(true, Ordering::Release);
                apply_uses = true;
                false
            } else {
                true
            }
        });
        let uses = pending_uses || launcher_uses;
        if uses {
            self.stop();
            self.fail(crate::script_permission::REVOKED.into());
        }
        uses || apply_uses
    }

    pub(crate) fn clips_active(&self) -> bool {
        self.clips_status().is_some()
    }

    /// Use the same startup capability as Handle::queue, even after project edits.
    pub(crate) fn audio_bin_active(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| handle.audio_bin)
    }

    pub(crate) fn clips_status(&self) -> Option<&LauncherStatus> {
        let status = &self.server.as_ref()?.launcher.as_ref()?.latest;
        (!status.ordinary).then_some(status)
    }

    pub(in crate::engine) fn audition_transport(&self) -> Option<&blue_data::project::Transport> {
        Some(&self.server.as_ref()?.audition.as_ref()?.transport)
    }

    pub(crate) fn shared_score_beat(&self) -> Option<f64> {
        if let Some(audition) = &self.server.as_ref()?.audition {
            return self
                .elapsed()
                .map(|elapsed| audition.transport.bounded_playhead(elapsed).0);
        }
        let snapshot = self.clips_status()?.state.as_ref()?;
        snapshot.score_participating.then_some(snapshot.beat)
    }

    /// Try a shared launcher before admitting Score. Only an ineligible
    /// compilation or pre-publication capability refusal can fall back.
    pub(crate) fn start_score_with_clips(
        &mut self,
        prepared: (ProjectDocument, Arc<EnginePlan>, Runtime),
        bindings: (Option<EngineLiveState>, Option<SharedScore>),
        (cwd, host): (Option<&Path>, blue_host::Options),
        looping: bool,
        meters: Option<MeterLayout>,
        cx: &mut Context<Self>,
    ) {
        if self.active() {
            return;
        }
        let (document, plan, runtime) = prepared;
        if !plan.compiled_from(&document) || plan.revision != document.revision() {
            self.fail("The prepared Score belongs to another project revision.".into());
            cx.notify();
            return;
        }
        // Metering alone keeps the shared launcher. It reads the advisory
        // meter topic instead of the ordinary meter request.
        let writer = bindings
            .0
            .as_ref()
            .is_some_and(EngineLiveState::requires_ordinary_writer);
        // Never trade away a scheduled writer, automation or a loop. A manual
        // Mixer hint still has to pass the worker's exact catalog check.
        let try_mixer = writer
            && !looping
            && bindings.1.is_none()
            && plan.playback.mixer_gate_bindings.is_some()
            && plan
                .controls
                .iter()
                .all(|control| !control.manual_locked && control.automation.is_none());
        if document.has_audio_bins()
            || plan.playback.panner_bindings.is_some()
            || (!try_mixer
                && (writer
                    || !plan.controls.is_empty()
                    || plan.playback.mixer_gate_bindings.is_some()))
        {
            self.start_plan(
                (None, plan, runtime),
                bindings,
                (cwd, None),
                looping,
                meters,
                cx,
            );
            return;
        }
        self.failed = false;
        self.reset_messages();
        let metering = meters.is_some();
        let bindings = (bindings.0, bindings.1, None);
        let (ordinary, live) =
            self.plan_request(plan, bindings, cwd, looping, meters, runtime.clone());
        let startup = Startup {
            runtime,
            metering,
            document,
            directory: cwd.map(Path::to_owned),
            host,
            for_play: false,
            ordinary: Some(ordinary),
            log: self.log.clone(),
            #[cfg(test)]
            capture_path: self.test_capture_path.clone(),
        };
        let compiled = Compiled::new(
            startup.document.document_id(),
            &startup.document.history_state(),
            cwd,
        );
        let transport = startup.document.clone();
        let keep = crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        match startup.start_with_recall(
            (LauncherCommand::PlayScore, None),
            self.generation.clone(),
            keep,
        ) {
            Ok((run, _)) => {
                self.compiled = Some(compiled);
                self.keep_transport(&transport);
                self.server = Some(run);
                self.live = live;
                self.monitor_run(cx);
            }
            Err(error) => self.fail(error.to_string()),
        }
        cx.notify();
    }

    /// `command_clips_for` with a command that can be given up.
    pub(crate) fn command_clips_recallable(
        &mut self,
        document: &ProjectDocument,
        owner: u64,
        command: LauncherCommand,
        recall: Arc<Recall>,
    ) -> Result<u64, String> {
        if let Some(handle) = (self.server.as_mut()).and_then(|run| run.launcher.as_mut()) {
            handle.recall = Some(recall);
        }
        let result = self.command_clips_for(document, owner, command);
        if let Some(handle) = (self.server.as_mut()).and_then(|run| run.launcher.as_mut()) {
            handle.recall = None;
        }
        result
    }

    /// A callback must carry the owner observed when it captured its intent.
    pub(crate) fn command_clips_for(
        &mut self,
        document: &ProjectDocument,
        owner: u64,
        command: LauncherCommand,
    ) -> Result<u64, String> {
        if self.pending.is_some() {
            return Err("Project Audio is yielding to audition.".into());
        }
        let run = self
            .server
            .as_mut()
            .ok_or("There is no Clip performance.")?;
        let handle = run
            .launcher
            .as_mut()
            .ok_or("There is no Clip performance.")?;
        if handle.latest.run != owner {
            return Err("The Clip performance was replaced.".into());
        }
        if let Some(live) = &self.live {
            live.queue().check()?;
        }
        let id = handle.queue(document, command)?;
        if let Some(worker) = &run.worker {
            worker.thread().unpark();
        }
        Ok(id)
    }
}
