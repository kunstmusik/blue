//! Validate UI requests and project worker receipts onto the active handle.
use super::*;

impl Handle {
    pub(in crate::engine::server) fn check_health(&self) -> Result<(), &'static str> {
        if self.published.is_poisoned()
            || self.live_ready.is_poisoned()
            || self.unheard.is_poisoned()
        {
            return Err("Clip playback coordination failed. Start playback again.");
        }
        self.refresher.as_ref().map_or(Ok(()), ClipRefresher::check)
    }

    pub(super) fn take_fallback(&mut self) -> Option<(u64, crate::engine::Gate)> {
        // Session capabilities may arrive one poll before the job's receipt.
        // Neither another request's refusal nor an empty result list suffices.
        let play = self.for_play.as_ref()?;
        if self.latest.run != play.run || self.latest.score_refused.is_none() {
            return None;
        }
        if self.check_health().is_err() {
            play.recall.recall();
            self.for_play = None;
            return None;
        }
        let result = self
            .latest
            .results
            .iter()
            .find(|r| r.request == play.request)?;
        if !finished(result.code) {
            return None;
        }
        let PendingPlay {
            run,
            request,
            recall,
        } = self.for_play.take()?;
        if result.code != ClipResultCode::Rejected || result.native_id.is_some() {
            recall.recall();
            return None;
        }
        recall
            .claim(DispatchClaim::Fallback { run, request })
            .then(|| (run, recall.gate.clone()))
    }

    pub(super) fn queue(
        &mut self,
        document: &ProjectDocument,
        command: LauncherCommand,
    ) -> Result<u64, String> {
        self.check_health()?;
        if self.latest.ordinary {
            return Err("Score is using ordinary playback in this run.".into());
        }
        if document.document_id() != self.latest.document
            || document.revision() != self.latest.revision
        {
            return Err("The project changed. Start a new Clip performance.".into());
        }
        if self.audio_bin {
            match &command {
                LauncherCommand::Scene { changes, .. } => {
                    if changes
                        .iter()
                        .any(|item| matches!(item, LauncherChange::Play { .. }))
                    {
                        if self.audio_revoked.load(Ordering::Acquire) {
                            return Err("Audio folder access has been withdrawn.".into());
                        }
                        if document.revision() != self.started {
                            return Err("The audio bin changed. Stop and launch it again.".into());
                        }
                    }
                }
                LauncherCommand::StopClip(_)
                | LauncherCommand::StopAll(_)
                | LauncherCommand::Cancel(_)
                | LauncherCommand::CancelTrack(..)
                | LauncherCommand::Park => {}
                _ => return Err("Stop the audio bin before starting another transport.".into()),
            }
        }
        self.enqueue(command)
    }

    fn enqueue(&mut self, command: LauncherCommand) -> Result<u64, String> {
        self.check_health()?;
        if matches!(&command, LauncherCommand::Audition(_)) {
            if !self.latest.powered || !self.latest.supports_shared_audition {
                return Err("Shared in-engine audition is unavailable.".into());
            }
            if self.transport_request.is_some() {
                return Err("Wait for the transport command to finish.".into());
            }
            let id = next_run();
            let observed_run = self.latest.state.as_ref().map_or(0, |s| s.run_token);
            self.requests
                .try_send(Job {
                    initial: false,
                    targets: None,
                    recall: self.recall.take(),
                    id,
                    command,
                    observed_run,
                })
                .map_err(|error| match error {
                    std::sync::mpsc::TrySendError::Full(_) => {
                        "The Clip engine is still handling earlier requests."
                    }
                    std::sync::mpsc::TrySendError::Disconnected(_) => {
                        "The Clip performance has ended."
                    }
                })?;
            self.transport_request = Some(id);
            return Ok(id);
        }
        if matches!(&command, LauncherCommand::StopAudition) {
            let id = next_run();
            let observed_run = self.latest.state.as_ref().map_or(0, |s| s.run_token);
            self.requests
                .try_send(Job {
                    initial: false,
                    targets: None,
                    recall: self.recall.take(),
                    id,
                    command,
                    observed_run,
                })
                .map_err(|error| match error {
                    std::sync::mpsc::TrySendError::Full(_) => {
                        "The Clip engine is still handling earlier requests."
                    }
                    std::sync::mpsc::TrySendError::Disconnected(_) => {
                        "The Clip performance has ended."
                    }
                })?;
            self.transport_request = Some(id);
            return Ok(id);
        }
        if self.latest.audition_active && !matches!(&command, LauncherCommand::Park) {
            return Err("Stop the active audition before controlling Clips.".into());
        }
        if let Some(request) = self.transport_request
            && self.latest.can_park()
            && matches!(command, LauncherCommand::Park)
        {
            self.park_after_request = true;
            if let Some(refresher) = &self.refresher {
                refresher.cancel_parked_launch(request);
            }
            // Stop also gives up the Play that this session was compiled for.
            self.for_play = None;
            return Ok(request);
        }
        let Some(observed_run) = self
            .latest
            .state
            .as_ref()
            .map(|state| state.run_token)
            .filter(|&run| {
                run != 0
                    || (self.latest.powered
                        && self.latest.input.ready()
                        && matches!(
                            &command,
                            LauncherCommand::Scene { .. } | LauncherCommand::PlayScore
                        ))
            })
        else {
            return Err(self
                .left_out
                .clone()
                .unwrap_or_else(|| "The Clip performance is still starting.".into()));
        };
        if matches!(
            &command,
            LauncherCommand::Scene { .. } | LauncherCommand::Return(..)
        ) && self
            .latest
            .state
            .as_ref()
            .is_some_and(|s| s.transport == ScheduledTransport::Paused)
        {
            return Err("Resume playback before reserving a Clip transition.".into());
        }
        let control = matches!(
            &command,
            LauncherCommand::Pause | LauncherCommand::Resume | LauncherCommand::Park
        );
        if self.transport_request.is_some() {
            return Err("Wait for the transport command to finish.".into());
        }
        if control {
            let valid = self
                .latest
                .state
                .as_ref()
                .is_some_and(|state| match command {
                    LauncherCommand::Pause => state.transport == ScheduledTransport::Playing,
                    LauncherCommand::Resume => state.transport == ScheduledTransport::Paused,
                    LauncherCommand::Park => {
                        self.latest.can_park()
                            && matches!(
                                state.transport,
                                ScheduledTransport::Playing
                                    | ScheduledTransport::Paused
                                    | ScheduledTransport::Draining
                            )
                    }
                    _ => false,
                });
            if !valid {
                return Err("The transport changed. Try again.".into());
            }
        }
        let id = next_run();
        self.requests
            .try_send(Job {
                initial: false,
                targets: ClipTargets::capture(&command, &self.latest),
                recall: self.recall.take(),
                id,
                command,
                observed_run,
            })
            .map_err(|error| match error {
                std::sync::mpsc::TrySendError::Full(_) => {
                    "The Clip engine is still handling earlier requests."
                }
                std::sync::mpsc::TrySendError::Disconnected(_) => "The Clip performance has ended.",
            })?;
        if control
            || (self.latest.powered
                && self
                    .latest
                    .state
                    .as_ref()
                    .is_some_and(|s| s.transport == ScheduledTransport::Parked))
        {
            self.transport_request = Some(id);
        }
        Ok(id)
    }

    pub(in crate::engine::server) fn elapsed(&self) -> Option<f64> {
        let state = self.latest.state.as_ref()?;
        let (start, seconds_per_beat) = self.latest.score_clock?;
        state
            .score_participating
            .then_some((state.beat - start).max(0.) * seconds_per_beat)
    }

    /// Whether edits are being held for a live pass that is still coming.
    pub(in crate::engine::server) fn holds_edits(&self) -> bool {
        !self.latest.ordinary && self.compiling.load(Ordering::Acquire)
    }

    /// Edits that were held for a live pass which is not coming.
    pub(in crate::engine::server) fn drop_held_edits(&mut self) -> bool {
        !self.compiling.load(Ordering::Acquire) && self.take_unheard().is_some()
    }

    pub(in crate::engine::server) fn take_live_ready(
        &mut self,
    ) -> Option<(LiveReady, Option<Unheard>)> {
        let ready = self.live_ready.lock().ok()?.take()?;
        Some((ready, self.take_unheard()))
    }

    fn take_unheard(&self) -> Option<Unheard> {
        self.unheard.lock().ok()?.take()
    }

    pub(in crate::engine::server) fn refresh(&mut self) {
        if let Ok(status) = self.published.lock() {
            if status.run != self.latest.run {
                return;
            }
            // Only UI-side input configuration can advance the document
            // revision independently of the immutable native schedule.
            let revision = self.latest.revision;
            self.latest = status.clone();
            self.latest.revision = revision;
            if self.latest.ordinary {
                // The prepared Score took over before any Clip submission.
                self.transport_request = None;
                self.park_after_request = false;
            } else if let Some(id) = self.transport_request
                && self
                    .latest
                    .results
                    .iter()
                    .any(|r| r.request == id && finished(r.code))
            {
                self.transport_request = None;
            }
        }
        // A start can advance the native token. Wait for its own receipt before
        // sending Stop to this same powered session. Coalesce repeated stops.
        if self.park_after_request
            && self.transport_request.is_none()
            && (self
                .latest
                .state
                .as_ref()
                .is_some_and(|s| s.transport == ScheduledTransport::Parked)
                || self.enqueue(LauncherCommand::Park).is_ok())
        {
            self.park_after_request = false;
        }
    }
}

#[cfg(test)]
pub(super) fn channel(
    document: &ProjectDocument,
    command: LauncherCommand,
) -> (Handle, Receiver<Job>, u64) {
    channel_with_recall(document, (command, None), false)
}

pub(super) fn channel_with_recall(
    document: &ProjectDocument,
    (command, recall): (LauncherCommand, Option<Arc<Recall>>),
    keep: bool,
) -> (Handle, Receiver<Job>, u64) {
    let latest = LauncherStatus {
        input: Port::for_document(document),
        powered: matches!(command, LauncherCommand::Power),
        startup_confirmed: false,
        mode_hold: Arc::new(if keep {
            OnceLock::from(AtomicBool::new(true))
        } else {
            OnceLock::new()
        }),
        document: document.document_id().into(),
        revision: document.revision(),
        run: next_run(),
        state: None,
        activations: Arc::default(),
        bindings: Arc::from([]),
        tracks: document.clips_snapshot().ok().map(|snapshot| {
            (snapshot.tracks.into_iter())
                .map(|track| (track.group_id, track.track_id))
                .collect()
        }),
        results: vec![],
        ordinary: false,
        supports_shared_audition: false,
        audition_active: false,
        startup_instruments: Arc::from([]),
        score_clock: None,
        score_end: None,
        score_refused: None,
        clip_notice: None,
        clips_waiting: false,
        clip_refresh_revision: document.revision(),
    };
    let (requests, worker) = sync_channel(REQUESTS);
    // A fresh queue always accepts its first command.
    let first_id = next_run();
    // A powered worker reports Parked before dispatch and while awaiting
    // confirmation. Stop must follow that first request onto its new token.
    let transport_request = (keep && !latest.powered).then_some(first_id);
    let _ = requests.try_send(Job {
        initial: true,
        targets: None,
        recall,
        id: first_id,
        observed_run: 0,
        command,
    });
    (
        Handle {
            recall: None,
            requests,
            published: Arc::new(Mutex::new(latest.clone())),
            live_ready: Arc::default(),
            unheard: Arc::default(),
            compiling: Arc::new(AtomicBool::new(true)),
            audio_bin: document.has_audio_bins() && !latest.powered,
            audio_revoked: Arc::default(),
            latest,
            started: document.revision(),
            transport_request,
            park_after_request: false,
            for_play: None,
            left_out: None,
            runs: [false; 4],
            ran: Arc::default(),
            refresher: None,
            last_clip_notice: None,
            last_clips_waiting: false,
        },
        worker,
        first_id,
    )
}
