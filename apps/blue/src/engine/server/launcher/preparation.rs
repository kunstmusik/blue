//! Prepare a single run and handle definitive refusals before playback starts.
use super::*;

use super::admission::channel_with_recall;
use super::worker::{perform, refuse_job, refuse_score};

impl Startup {
    #[cfg(test)]
    pub(super) fn start(
        self,
        first: LauncherCommand,
        generation: Arc<Mutex<()>>,
    ) -> std::io::Result<(Run, u64)> {
        self.start_with_recall((first, None), generation, false)
    }

    pub(super) fn start_with_recall(
        self,
        first: (LauncherCommand, Option<Arc<Recall>>),
        generation: Arc<Mutex<()>>,
        keep: bool,
    ) -> std::io::Result<(Run, u64)> {
        let (mut handle, pending, first_id) = channel_with_recall(&self.document, first, keep);
        handle.audio_revoked = self.host.audio_revoked.clone();
        let needs = crate::script_permission::restart_needs(&self.document);
        handle.runs = [
            needs.javascript.is_some() && self.host.javascript,
            needs.java.is_some() && self.host.java.is_some(),
            needs.external.is_some() && self.host.external,
            needs.clojure.is_some()
                && self
                    .host
                    .java
                    .as_ref()
                    .is_some_and(|j| !j.clojure_dependencies.is_empty()),
        ];
        let ran = handle.ran.clone();
        let run = handle.latest.run;
        let published = handle.published.clone();
        let hand_over = HandOver {
            ready: handle.live_ready.clone(),
            unheard: handle.unheard.clone(),
        };
        let compiling = handle.compiling.clone();
        let cancelled = Arc::<AtomicBool>::default();
        let token = cancelled.clone();
        let refresh_channel = ClipRefreshChannel::new(cancelled.clone());
        if !self.document.has_audio_bins() || self.document.has_sound_object_loops() {
            handle.refresher = Some(ClipRefresher::spawn(refresh_channel.clone())?);
        }
        let current = Arc::<Mutex<Observation>>::default();
        let monitor = current.clone();
        // A Clip-first launch may add assignment publication to the exact
        // routed image it admits. Keep Score-first fallback ownership separate.
        let shared = (self.ordinary.is_none() && !self.for_play && !handle.audio_bin)
            .then(|| Schedule::launcher(&self.document, self.metering));
        let schedule = self
            .ordinary
            .as_ref()
            .and_then(|request| match &request.shared {
                Some(SharedRequest::Scheduled(_, schedule, _)) => Some(schedule.clone()),
                _ => None,
            })
            .or_else(|| shared.clone());
        let (pause, pause_rx) = if self
            .ordinary
            .as_ref()
            .is_some_and(|request| request.shared.is_some())
        {
            let (handle, endpoint) = super::super::pause_channel(next_run());
            (Some(handle), Some(endpoint))
        } else {
            (None, None)
        };
        let worker = spawn_worker("blue-clip-launcher", generation, move || {
            self.perform(
                run,
                pending,
                published,
                hand_over,
                (compiling, ran),
                token,
                pause_rx,
                monitor,
                refresh_channel,
                shared,
            )
        })?;
        Ok((
            Run {
                schedule,
                audition: None,
                launcher: Some(handle),
                pause,
                cancelled,
                current,
                worker: Some(worker),
                latest: Observation::default(),
            },
            first_id,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn perform(
        self,
        run: u64,
        pending: Receiver<Job>,
        published: Arc<Mutex<LauncherStatus>>,
        hand_over: HandOver,
        (compiling, ran): (Arc<AtomicBool>, Arc<AtomicBool>),
        token: Arc<AtomicBool>,
        pause: Option<super::super::PauseEndpoint>,
        observation: Arc<Mutex<Observation>>,
        refresh_channel: Arc<ClipRefreshChannel>,
        shared: Option<Schedule>,
    ) -> Result<(), String> {
        struct CancelOnDrop(Arc<ClipRefreshChannel>);
        impl Drop for CancelOnDrop {
            fn drop(&mut self) {
                self.0.cancel();
            }
        }
        let _cancel_refresher = CancelOnDrop(refresh_channel.clone());
        if token.load(Ordering::Acquire) {
            return Ok(());
        }
        #[cfg(test)]
        let null_capture = self.capture_path.is_some();
        #[cfg(not(test))]
        let null_capture = false;
        let attempt = (|| {
            // Scripts run here, under the launch permissions and this run's
            // cancellation.
            let mut options = self.host.clone();
            options.cancelled = token.clone();
            // Power remains an input session. Only an explicit launch
            // can authorize preparing the sample, never Score playback.
            let powered = published
                .lock()
                .map_err(|_| "Input observation failed.")?
                .powered;
            let mixer_score = self
                .ordinary
                .as_ref()
                .filter(|request| request.plan.playback.mixer_gate_bindings.is_some());
            // A saved curve needs its own sealed, host-free admission. Neither
            // a plain launcher nor the input-only fallback can install it.
            let mut input_only = None;
            let automated = if self.ordinary.is_none()
                && !self.for_play
                && self.document.has_launch_items()
                && !self.document.has_audio_bins()
                && self.document.has_automated_send()
            {
                match self.document.prepare_automated_launcher(
                    self.metering,
                    blue_data::project::ClipHost {
                        cancelled: Some(token.clone()),
                        ..Default::default()
                    },
                ) {
                    Ok(prepared) if prepared.matches(&self.document) => Some(prepared),
                    Ok(_) => {
                        return Err(
                            "Saved Send automation belongs to another project revision.".into()
                        );
                    }
                    Err(error)
                        if token.load(Ordering::Acquire) || error.is_live_state_unavailable() =>
                    {
                        return Err(error.to_string().into());
                    }
                    Err(error) if powered => {
                        // No host session was attempted. An unsupported layout
                        // can still use explicit Power for managed input only.
                        input_only = Some(format!(
                            "Saved Send automation cannot launch Clips: {error}"
                        ));
                        None
                    }
                    Err(error) => {
                        return Err(format!(
                            "Cannot launch Clips with saved Send automation: {error}"
                        )
                        .into());
                    }
                }
            } else {
                None
            };
            let clips = if let Some(prepared) = &automated {
                Ok((prepared.score().clone(), prepared.plan().clone(), None))
            } else if let Some(reason) = &input_only {
                Err(reason.clone())
            } else if mixer_score.is_some() {
                // The ordinary compilation already used the project grants.
                // A second preparation must never invoke a host, even for a
                // script that appears only in a dormant bin.
                prepare_mixer_clips(&self.document, self.metering, &token)
                    .map(|(score, plan)| (score, Arc::new(plan), None))
            } else if powered && self.document.has_audio_bins() {
                Err("Stop Project Audio before launching an audio bin.".into())
            } else {
                blue_host::prepare_launcher(&self.document, self.metering, &options)
                    .map(|(score, plan, media)| (score, Arc::new(plan), media))
            };
            ran.store(true, Ordering::Release);
            if clips.is_err()
                && published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .powered
            {
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let scheduled = match input_only {
                    Some(reason) => Err(reason),
                    None => self
                        .document
                        .prepare_scheduled_score_with(self.metering)
                        .map_err(|error| error.to_string()),
                };
                let (score, live_plan) = match scheduled {
                    Ok(score) => (score, None),
                    Err(reason) => {
                        let (score, plan) = self
                            .document
                            .prepare_live_input_plan_with(self.metering)
                            .map_err(|error| LauncherError::Unavailable(error.to_string()))?;
                        capture(
                            format!("Score join unavailable ({reason}). Powering input only.\n")
                                .as_bytes(),
                            self.log.clone(),
                        );
                        (score, Some(plan))
                    }
                };
                if self.document.has_launch_items()
                    && let Err(reason) = &clips
                {
                    capture(
                        format!("Clips unavailable. {reason}\n").as_bytes(),
                        self.log.clone(),
                    );
                }
                let live_only = live_plan.is_some();
                // Controls reach a shared Score too, not only an input pass.
                let live_plan =
                    live_plan.or_else(|| self.document.bind_launcher_plan(&score.startup).ok());
                let controls = match live_plan {
                    Some(plan) => {
                        let state = plan.live_state(&self.document).map_err(|e| e.to_string())?;
                        Some((Arc::new(plan), state))
                    }
                    None => None,
                };
                compiling.store(controls.is_some(), Ordering::Release);
                // A Score-only project can use the same participant queue as
                // a launcher. Publish its qualified events without inventing a
                // Track or Clip. A backend without Clip feedback can still
                // power input through its original scheduled procedure.
                // The session's startup declares the meter channels, so its
                // binding map is the layout the shared pass reads.
                let meters = self.shared_pass(score.startup.meter_binding_map.as_ref(), run);
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let endpoint = Endpoint::open(&self.runtime, &token, null_capture)?;
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let configure = || {
                    let config = self.session_config(&endpoint, token.clone(), meters.as_ref());
                    #[cfg(test)]
                    let config = {
                        let mut config = config;
                        config.capture_path = self.capture_path.clone();
                        config.paced_capture = config.capture_path.is_some();
                        config
                    };
                    config
                };
                if !live_only && !self.document.has_launch_items() {
                    let prepared = PreparedClipScore::from(score.clone());
                    let saved = prepared
                        .saved_loop(&self.document)
                        .map_err(|e| LauncherError::Unavailable(e.to_string()))?;
                    let attempt = perform(
                        (
                            prepared,
                            saved,
                            meters
                                .clone()
                                .map(|pass| Pass::new(pass, observation.clone())),
                            controls.as_ref().map(|(plan, state)| Controls {
                                orchestra: None,
                                automated: None,
                                plan: plan.clone(),
                                state: state.clone(),
                                routing: None,
                                inserts: None,
                                require_routing: false,
                                hand_over: hand_over.clone(),
                            }),
                            None,
                        ),
                        configure(),
                        (run, self.for_play),
                        &pending,
                        &published,
                        &token,
                        &self.log,
                        None,
                    );
                    match powered_admission(attempt, &token)? {
                        None => return Ok(()),
                        Some(reason) => capture(
                            format!("Score join unavailable ({reason}). Powering input only.\n")
                                .as_bytes(),
                            self.log.clone(),
                        ),
                    }
                }
                let mut live_bundle = controls
                    .map(|(plan, state)| (plan, state, crate::engine::live::Queue::default()));
                let prepare = |score: &ScheduledScore, plan: Option<&EnginePlan>| {
                    EngineSession::prepare_input_with_plan(configure(), score, plan, run)
                };
                let mut session =
                    match prepare(&score, live_bundle.as_ref().map(|(plan, ..)| plan.as_ref())) {
                        Ok(session) => session,
                        Err(error) => {
                            // Code of an effect that is off must not keep
                            // Project Audio from starting. The Score's own
                            // startup holds that code too.
                            let stubbed = live_bundle
                                .as_ref()
                                .filter(|_| {
                                    compile_rejected(&error) && !token.load(Ordering::Acquire)
                                })
                                .and_then(|(plan, ..)| plan.without_closed_effects());
                            let (Some(plan), Some((sounding, _, queue))) =
                                (stubbed, &mut live_bundle)
                            else {
                                return Err(error.to_string().into());
                            };
                            let mut without = score.clone();
                            sounding.stub_closed_effects(&mut without.startup.csd_text);
                            let session =
                                prepare(&without, Some(&plan)).map_err(|e| e.to_string())?;
                            *sounding = Arc::new(plan);
                            queue.left_out(sounding.clone());
                            session
                        }
                    };
                let mut meters = meters.map(|pass| Pass::new(pass, observation.clone()));
                if let Some(schedule) = &shared {
                    schedule.elect_input_only(&self.log)?;
                }
                let mut live_delivery = if let Some((plan, state, queue)) = live_bundle {
                    hand_over.publish(plan.clone(), state, queue.clone(), None)?;
                    Some((plan, queue, crate::engine::live::Delivery::default()))
                } else {
                    None
                };
                let port = published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .input
                    .clone();
                let mut input = if live_only {
                    Performer::live_only(
                        port,
                        LiveTargets::from_startup(&score.startup.midi_instrument_targets),
                    )
                } else {
                    Performer::new(port)
                };
                let mut failed = FailedEffects::default();
                let mut reports = VecDeque::new();
                let unshared = match &clips {
                    Err(reason) if self.document.has_launch_items() => {
                        format!("Clips are unavailable. {reason}")
                    }
                    _ => "The Score cannot share Project Audio.".into(),
                };
                if self.for_play {
                    refuse_score(&published, &unshared)?;
                }
                let hold = published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .mode_hold
                    .clone();
                while !token.load(Ordering::Acquire) {
                    let mut state = session.state().map_err(|e| e.to_string())?;
                    if failed.observe(&state.output)
                        && let Some((_, queue, _)) = &live_delivery
                    {
                        queue.notify(blue_data::project::EFFECT_FAILED);
                    }
                    if !state.output.is_empty() {
                        capture(state.output.as_slice(), self.log.clone());
                    }
                    // A live-input session has no transport and renders
                    // for its whole life.
                    if let Some(pass) = &mut meters {
                        pass.observe_input(&mut state, &self.log);
                    }
                    if !state.running {
                        return Err("Project Audio stopped unexpectedly.".into());
                    }
                    if let Some((plan, queue, delivery)) = live_delivery.as_mut() {
                        delivery.flush(plan, queue, &mut session, &self.log)?;
                        if let Some(pass) = &meters {
                            queue.sync_meter_routes(&pass.current)?;
                        }
                    }
                    input.pump(&mut session, &self.log)?;
                    match pending.try_recv() {
                        Ok(Job {
                            command: LauncherCommand::YieldAudition { token, reply },
                            ..
                        }) => {
                            if !token.load(Ordering::Acquire)
                                && live_delivery
                                    .as_ref()
                                    .is_none_or(|(_, queue, _)| !queue.has_pending())
                                && input.suspend_if_idle()
                            {
                                drop(session);
                                let _ = reply.try_send(true);
                                return Ok(());
                            }
                            let _ = reply.try_send(false);
                        }
                        // There is no Clip transport to take anything else.
                        Ok(job) => refuse_job(&published, &mut reports, job, &unshared)?,
                        Err(TryRecvError::Empty)
                            if hold.get().is_some_and(|h| !h.load(Ordering::Acquire))
                                && live_delivery
                                    .as_ref()
                                    .is_none_or(|(_, queue, _)| !queue.has_pending())
                                && input.suspend_if_idle() =>
                        {
                            return Ok(());
                        }
                        Err(_) => {}
                    }
                    thread::park_timeout(Duration::from_millis(8));
                }
                return Ok(());
            }
            let (score, plan, media) = clips.map_err(LauncherError::Unavailable)?;
            let controls = if let Some(prepared) = &automated {
                Some(Controls {
                    orchestra: None,
                    automated: Some((&self.document, prepared)),
                    routing: Some((prepared.routing().clone(), prepared.state().clone())),
                    inserts: None,
                    require_routing: true,
                    plan,
                    state: prepared.state().as_ref().clone(),
                    hand_over: hand_over.clone(),
                })
            } else if media.is_none() {
                let clips_first = self.ordinary.is_none() && !self.for_play;
                let routing = if let Some(request) = mixer_score {
                    Some(score_routing(&self.document, &request.plan, &score, &plan)?)
                } else if clips_first {
                    shared_routing(&self.document, &score, &plan)?
                } else {
                    None
                };
                let state = plan.live_state(&self.document).map_err(|e| e.to_string())?;
                let inserts = if routing.is_some() {
                    shared_inserts(&self.document, &score, &plan)?
                } else {
                    None
                };
                // A saved delay needs its exact retained site. It cannot
                // replace a Score-first writer or serve as a cold insert.
                let routing = match routing {
                    None if clips_first => shared_layout(
                        &self.document,
                        &plan,
                        self.document
                            .prepare_shared_delay_mixer_routing(&score, &plan),
                    )?,
                    layout => layout,
                };
                Some(Controls {
                    orchestra: shared.map(|schedule| (&self.document, schedule)),
                    inserts,
                    routing,
                    require_routing: mixer_score.is_some(),
                    automated: None,
                    plan,
                    state,
                    hand_over: hand_over.clone(),
                })
            } else {
                compiling.store(false, Ordering::Release);
                None
            };
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(ordinary) = &self.ordinary {
                if score.start_beat != ordinary.plan.render_start {
                    return Err(LauncherError::Unavailable(
                        "Prepared Clips and Score have different render ranges.".into(),
                    ));
                }
                if score.events.is_empty() {
                    return Err(LauncherError::Unavailable(
                        "There are no eligible Score events for shared playback.".into(),
                    ));
                }
            }
            // The session's startup declares the meter channels, so its
            // binding map is the layout the shared pass reads.
            let meters = self.shared_pass(score.startup.meter_binding_map.as_ref(), run);
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let endpoint = Endpoint::open(&self.runtime, &token, null_capture)?;
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let config = self.session_config(&endpoint, token.clone(), meters.as_ref());
            #[cfg(test)]
            let config = capture_config(config, self.capture_path.clone());
            let saved = score
                .saved_loop(&self.document)
                .map_err(|e| LauncherError::Unavailable(e.to_string()))?;
            perform(
                (
                    score,
                    saved,
                    meters.map(|pass| Pass::new(pass, observation.clone())),
                    controls,
                    media,
                ),
                config,
                (run, self.for_play),
                &pending,
                &published,
                &token,
                &self.log,
                Some(refresh_channel.clone()),
            )
        })();
        // A refresh failure is never a capability refusal or normal Stop.
        refresh_channel.check()?;
        match (attempt, self.ordinary) {
            (Ok(()), _) => Ok(()),
            (Err(_), _) if token.load(Ordering::Acquire) => Ok(()),
            (Err(LauncherError::Unavailable(reason)), Some(ordinary)) => {
                capture(
                    format!("Shared Clips unavailable ({reason}). Playing the prepared Score.\n")
                        .as_bytes(),
                    self.log.clone(),
                );
                published
                    .lock()
                    .map_err(|_| "Clip observation failed")?
                    .ordinary = true;
                compiling.store(false, Ordering::Release);
                // The ordinary pass owns the run's meters from here on.
                observation
                    .lock()
                    .map_err(|_| "Playback observation failed")?
                    .meters = Metering::active(ordinary.meters.clone());
                ordinary.perform(token, pause, observation)
            }
            // Stay until Play has been moved elsewhere, answering meanwhile.
            (Err(LauncherError::Unavailable(reason)), None) if self.for_play => {
                refuse_score(&published, &reason).map_err(LauncherError::message)?;
                compiling.store(false, Ordering::Release);
                let mut reports = VecDeque::new();
                while !token.load(Ordering::Acquire) {
                    refresh_channel.check()?;
                    match pending.try_recv() {
                        Ok(job) => refuse_job(&published, &mut reports, job, &reason)
                            .map_err(LauncherError::message)?,
                        Err(TryRecvError::Disconnected) => break,
                        Err(TryRecvError::Empty) => thread::park_timeout(Duration::from_millis(16)),
                    }
                }
                Ok(())
            }
            (Err(error), _) => Err(error.message()),
        }
    }
}

impl Startup {
    /// A shared session reads meters from the advisory topic only, never
    /// through the ordinary meter manifest.
    pub(super) fn session_config(
        &self,
        endpoint: &Endpoint,
        token: Arc<AtomicBool>,
        meters: Option<&MeterPass>,
    ) -> EngineConfig {
        let mut config = endpoint.configure(token, self.directory.clone(), None);
        config.shared_meters = meters.map(|pass| pass.manifest().to_owned());
        config
    }

    /// The session's startup declares the meter channels, so its binding map
    /// is the layout the shared pass reads.
    pub(super) fn shared_pass(
        &self,
        bindings: Option<&MeterBindingMap>,
        run: u64,
    ) -> Option<MeterPass> {
        if !self.metering {
            return None;
        }
        crate::project::meter_layout(
            self.document.document_id().into(),
            self.document.revision(),
            &self.document,
            bindings?,
        )
        .map(|layout| MeterPass::new(layout, run))
    }
}

#[cfg(test)]
pub(super) fn capture_config(
    mut config: EngineConfig,
    path: Option<std::path::PathBuf>,
) -> EngineConfig {
    config.capture_path = path;
    config.paced_capture = config.capture_path.is_some();
    config
}

pub(super) fn shared_routing(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<Option<SharedRouting>, String> {
    shared_layout(doc, plan, doc.prepare_shared_mixer_routing(score, plan))
}

pub(super) fn shared_inserts(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<Option<SharedRouting>, String> {
    shared_layout(
        doc,
        plan,
        doc.prepare_shared_cold_mixer_routing(score, plan),
    )
}

fn shared_layout(
    doc: &ProjectDocument,
    plan: &EnginePlan,
    prepared: Result<LiveMixerRoutingStartup, blue_data::project::CompileError>,
) -> Result<Option<SharedRouting>, String> {
    let layout = match prepared {
        Ok(layout) => layout,
        Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
        Err(_) => return Ok(None),
    };
    match layout.live_state(plan, doc) {
        Ok(state) => Ok(Some((Arc::new(layout), Arc::new(state)))),
        Err(blue_data::project::LiveControlError::StateUnavailable) => {
            Err("Shared Mixer controls unavailable.".into())
        }
        Err(_) => Ok(None),
    }
}

pub(super) fn prepare_mixer_clips(
    doc: &ProjectDocument,
    metering: bool,
    token: &Arc<AtomicBool>,
) -> Result<(PreparedClipScore, EnginePlan), String> {
    doc.prepare_clips(
        metering,
        blue_data::project::ClipHost {
            cancelled: Some(token.clone()),
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())
}

/// Score-first may replace the prepared ordinary writer only with the same
/// manual controls and gate layout. The launcher owns independent gate memory
/// and its own sealed startup, including the final Mixer after every source.
pub(super) fn score_routing(
    doc: &ProjectDocument,
    ordinary: &EnginePlan,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<SharedRouting, LauncherError> {
    let unavailable = || {
        LauncherError::Unavailable("The launcher cannot preserve the prepared Score Mixer.".into())
    };
    // Shared Score stops at the last event. Keep the ordinary writer
    // whenever it owns an additional release interval after that event.
    if doc.mixer_snapshot().extra_render_time != 0.
        || score.bounded
        || score.start_beat != 0.
        || ordinary.playback.meter_binding_map != score.startup.meter_binding_map
        || !ordinary.can_share_mixer_with_launcher(doc, plan)
    {
        return Err(unavailable());
    }
    shared_routing(doc, score, plan)?.ok_or_else(unavailable)
}

// perform only reports Unavailable on capability refusal during preparation.
// Never restart a failed or ambiguously completed performance.
pub(super) fn powered_admission(
    result: Result<(), LauncherError>,
    cancelled: &AtomicBool,
) -> Result<Option<String>, LauncherError> {
    match result {
        Err(LauncherError::Unavailable(reason)) if !cancelled.load(Ordering::Acquire) => {
            Ok(Some(reason))
        }
        result => result.map(|_| None),
    }
}
