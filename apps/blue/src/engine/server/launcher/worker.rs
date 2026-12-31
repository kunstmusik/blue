//! Serve one engine session, coordinating refresh, command retirement and delivery.
use super::*;

// A host capability refusal is guaranteed to precede performance. No
// ambiguous failure may cause another attempt against the same output.
pub(super) fn try_voice<T>(
    result: Result<T, EngineError>,
    cancelled: &AtomicBool,
) -> Result<Option<T>, EngineError> {
    match result {
        Err(EngineError::UnsupportedCapability(_)) if !cancelled.load(Ordering::Acquire) => {
            Ok(None)
        }
        result => result.map(Some),
    }
}

pub(super) fn shared_bank(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
    layout: &LiveMixerRoutingStartup,
) -> Result<Option<blue_data::project::SharedOrchestraBank>, EngineError> {
    match doc.prepare_shared_orchestra_bank(score, plan, layout) {
        Ok(bank) => Ok(Some(bank)),
        Err(error) if error.is_live_state_unavailable() => {
            Err(EngineError::InvalidInput(error.to_string()))
        }
        Err(_) => Ok(None),
    }
}

/// Only the compiler's definitive refusal is safe to retry with the original
/// Send-only companion. Keep its controls paired with the actual admission.
pub(super) fn admit_shared_layout<T>(
    plain: &SharedRouting,
    inserts: Option<&SharedRouting>,
    cancelled: &AtomicBool,
    mut prepare: impl FnMut(&LiveMixerRoutingStartup) -> Result<T, EngineError>,
) -> (SharedRouting, Result<T, EngineError>) {
    if let Some(inserts) = inserts {
        match prepare(&inserts.0) {
            Err(EngineError::UnsupportedCapability(EngineError::SHARED_MIXER_COMPILE_REFUSAL))
                if !cancelled.load(Ordering::Acquire) => {}
            result => return (inserts.clone(), result),
        }
    }
    (plain.clone(), prepare(&plain.0))
}

/// A clip pass plays a whole project, so keys follow the instruments it
/// declared. A scheduled Score keeps the single voice it was checked for.
pub(super) fn performer(port: Port, score: &PreparedClipScore) -> Performer {
    if score.clips.is_empty() {
        Performer::new(port)
    } else {
        Performer::live_only(
            port,
            LiveTargets::from_startup(&score.startup.midi_instrument_targets),
        )
    }
}

/// What one launcher pass plays: score, saved loop, meters and controls.
type Performance<'a> = (
    PreparedClipScore,
    Option<(f64, f64)>,
    Option<Pass>,
    Option<Controls<'a>>,
    Option<blue_host::PreparedClipMedia>,
);

#[allow(clippy::too_many_arguments)]
pub(super) fn perform(
    (score, saved_loop, mut meters, controls, media): Performance<'_>,
    config: EngineConfig,
    (run, for_play): (u64, bool),
    pending: &Receiver<Job>,
    published: &Mutex<LauncherStatus>,
    cancelled: &AtomicBool,
    log: &Log,
    refresh_channel: Option<Arc<ClipRefreshChannel>>,
) -> Result<(), LauncherError> {
    let mut status = published
        .lock()
        .map_err(|_| "Clip observation failed")?
        .clone();
    if score.document != status.document || score.revision != status.revision {
        return Err("The compiled Clip graph belongs to another project revision.".into());
    }
    status.bindings = score
        .clips
        .iter()
        .map(|clip| LauncherBinding {
            clip_id: clip.clip_id.clone(),
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            retained_instances: Arc::from([]),
        })
        .collect();
    status.startup_instruments = startup_instruments(&score.startup.csd_text).into();
    status.score_end = (!score.events.is_empty()).then_some(score.end_beat);
    let no_score = (for_play && score.events.is_empty())
        .then_some("There are no eligible Score events for shared playback.");
    status.score_refused = no_score.map(str::to_owned);
    status.score_clock = score
        .tempo
        .first()
        .map(|point| (score.start_beat, 60. / point.bpm));
    let startup_timeout = config.request_timeout;
    let queue = crate::engine::live::Queue::default();
    let mut plan = controls.as_ref().map(|controls| controls.plan.clone());
    let prepare = |score: &PreparedClipScore, plan: Option<&EnginePlan>| {
        if let Some(media) = &media {
            EngineSession::prepare_audio_clip(config.clone(), media, run)
        } else {
            EngineSession::prepare_clips_with_plan(config.clone(), score, plan, run, saved_loop)
        }
    };
    let mut routing = controls.as_ref().and_then(|c| c.routing.clone());
    let automated = controls.as_ref().and_then(|c| c.automated);
    let mut orchestra = None;
    let mut admission = if let Some((_, prepared)) = automated {
        if !plan
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, prepared.plan()))
            || !routing.as_ref().is_some_and(|(layout, state)| {
                Arc::ptr_eq(layout, prepared.routing()) && Arc::ptr_eq(state, prepared.state())
            })
            || media.is_some()
            || for_play
        {
            return Err("Saved Send automation needs its original shared layout.".into());
        }
        EngineSession::prepare_automated_launcher(config.clone(), prepared, run, saved_loop)
    } else if let (Some(plain), Some(plan)) = (&routing, plan.as_deref()) {
        let inserts = controls.as_ref().and_then(|c| c.inserts.as_ref());
        let (admitted, result) = admit_shared_layout(plain, inserts, cancelled, |layout| {
            // Keep the insert-capable bank first. A definite voice refusal
            // retries this exact routing image before considering another.
            if let Some((doc, schedule)) = controls.as_ref().and_then(|c| c.orchestra.as_ref())
                && let Some(bank) = shared_bank(doc, &score, plan, layout)?
                && let Some(session) = try_voice(
                    EngineSession::prepare_clips_with_orchestra_bank(
                        config.clone(),
                        &score,
                        plan,
                        layout,
                        &bank,
                        run,
                        saved_loop,
                    ),
                    cancelled,
                )?
            {
                orchestra = Some((schedule.clone(), bank));
                return Ok(session);
            }
            EngineSession::prepare_clips_with_routing(
                config.clone(),
                &score,
                plan,
                layout,
                run,
                saved_loop,
            )
        });
        routing = Some(admitted);
        match result {
            Err(EngineError::UnsupportedCapability(reason))
                if !cancelled.load(Ordering::Acquire) =>
            {
                // Score-first has an exact, already compiled fallback. Only
                // Power/Clips can negotiate a plain launcher instead.
                if controls.as_ref().is_some_and(|c| c.require_routing) {
                    return Err(LauncherError::Unavailable(reason.into()));
                }
                routing = None;
                prepare(&score, Some(plan))
            }
            result => result,
        }
    } else {
        prepare(&score, plan.as_deref())
    };
    // Code of an effect that is off must not keep the launcher from starting.
    if let Err(error) = &admission
        && routing.is_none()
        && compile_rejected(error)
        && !cancelled.load(Ordering::Acquire)
        && let Some(sounding) = &mut plan
        && let Some(without) = sounding.without_closed_effects()
    {
        let mut stubbed = score.clone();
        sounding.stub_closed_effects(&mut stubbed.startup.csd_text);
        admission = prepare(&stubbed, Some(&without));
        if admission.is_ok() {
            *sounding = Arc::new(without);
            queue.left_out(sounding.clone());
        }
    }
    let mut session = match admission {
        Ok(session) => session,
        Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
        Err(EngineError::UnsupportedCapability(reason)) => {
            return Err(LauncherError::Unavailable(reason.into()));
        }
        Err(error) => return Err(error.to_string().into()),
    };
    let refresh_channel =
        refresh_channel.filter(|_| media.is_none() || score.compiled_graph.is_some());
    status.supports_shared_audition =
        media.is_none() && session.supports_shared_audition().unwrap_or(false);
    let mut input = if media.is_none()
        && session
            .supports_managed_input()
            .map_err(|e| e.to_string())?
    {
        // Retention is optional for Play and Launch. Negotiate input first,
        // preserving ordinary playback on engines without that capability.
        status.powered |= status.mode_hold.get().is_some();
        Some(performer(status.input.clone(), &score))
    } else if status.powered {
        return Err("Project Audio requires managed note input in Blue Engine.".into());
    } else {
        None
    };
    // Hand the UI the running controls. Edits made since the compile follow.
    let mut live = if let Some(controls) = controls {
        let plan = plan.unwrap_or(controls.plan);
        if routing.is_some() {
            queue.seed_shared_controls(&session)?;
        }
        let mut delivery = crate::engine::live::Delivery::default();
        if let Some((doc, prepared)) = automated {
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            delivery.accept_startup_curve(&queue, doc, prepared)?;
        }
        controls
            .hand_over
            .publish(plan.clone(), controls.state, queue.clone(), routing)?;
        Some((plan, delivery))
    } else {
        None
    };
    let mut failed = FailedEffects::default();
    let mut reports: VecDeque<Report> = VecDeque::new();
    let mut score_first = false;
    let mut confirmation = None;
    let mut graph_state = if let Some(channel) = &refresh_channel
        && let Some(base) = ClipGraphBase::from_prepared(&score)
    {
        channel.set_engine_thread(thread::current());
        channel.install_base(Arc::new(base));
        Some(ClipGraphState::from_initial(&score))
    } else {
        None
    };
    let assignment = if let Some((schedule, bank)) = orchestra {
        schedule.install_shared(bank)?;
        Some(schedule)
    } else {
        None
    };
    let mut last_clip_notice: Option<String> = None;
    let mut launches = VecDeque::new();
    let mut retirement_since = None;
    let mut repoll_after_publish = false;
    let mut pending_refresh: Option<refresh::ClipRefreshPrepared> = None;
    while !cancelled.load(Ordering::Acquire) {
        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        queue.check()?;
        let (state, returns) = match session.observe_clips_with_meters() {
            Ok(state) => state,
            Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
            Err(error) => return Err(error.to_string().into()),
        };
        check_retirement(
            &mut retirement_since,
            state.commands_in_flight,
            Instant::now(),
            startup_timeout,
        )?;
        if live.is_some() && failed.observe(&state.output) {
            queue.notify(blue_data::project::EFFECT_FAILED);
        }
        if !state.output.is_empty() {
            capture(state.output.as_slice(), log.clone());
        }
        if let Some(pass) = &mut meters {
            pass.deliver(&state, returns.as_ref(), status.powered, log);
        }
        if let Some((plan, delivery)) = &mut live {
            delivery.flush(plan, &queue, &mut session, log)?;
            if let Some(pass) = &meters {
                queue.sync_meter_routes(&pass.current)?;
            }
        }
        if let Some(schedule) = &assignment
            && schedule.deliver_shared(&mut session, cancelled, log)?
        {
            // Compilation can outlive the transport observation. Repoll
            // before submitting a Clip refresh, launch or audition against it.
            continue;
        }
        if let Some(input) = &mut input {
            input.pump(&mut session, log)?;
        }
        observe(&mut reports, &state, log);
        if let Some(deadline) = confirmation {
            let report = reports.front().ok_or("Missing initial Clip request")?;
            if status.observe_start(&report.result, state.run_token, Instant::now() < deadline)? {
                confirmation = None;
            }
        }
        if let Some(channel) = &refresh_channel {
            pending_refresh = channel.take_prepared().or_else(|| {
                pending_refresh
                    .take()
                    .filter(|item| channel.current(item.document_revision))
            });
            channel.check()?;
        }
        // Publication consumes the observation, even on refusal. On the
        // next poll, or while a Track is pending, keep the candidate
        // queued and let Stop and cancellation reach the engine below.
        if !std::mem::take(&mut repoll_after_publish)
            && confirmation.is_none()
            && can_refresh_clips(&state)
            && let Some(graph) = &mut graph_state
            && let Some(channel) = &refresh_channel
            && let Some(prepared) = pending_refresh.take()
            && channel.current(prepared.document_revision)
        {
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(message) = prepared.failure {
                graph.record_publish_failure(message, prepared.batch, prepared.document_revision);
            } else {
                let plan = graph.plan_batch(&prepared.batch, &state);
                if let Some(candidate) = plan.candidate {
                    let score = candidate.score.clone();
                    // Planning can overlap a new edit. Never retry a fenced
                    // revision after it has been superseded.
                    queue.check()?;
                    match channel.try_publish(&prepared, || {
                        repoll_after_publish = true;
                        session.publish_clips_revision(score, None)
                    })? {
                        refresh::Publication::Superseded => {}
                        refresh::Publication::Applied => {
                            status.bindings = graph
                                .commit(candidate, plan.refusals, prepared.document_revision)
                                .into();
                        }
                        refresh::Publication::Rejected(DeliveryError::Fenced) => {
                            pending_refresh = Some(prepared);
                        }
                        refresh::Publication::Rejected(DeliveryError::Unresolved(_))
                            if cancelled.load(Ordering::Acquire) =>
                        {
                            return Ok(());
                        }
                        refresh::Publication::Rejected(DeliveryError::Unresolved(error)) => {
                            return Err(format!("{error} Start playback again.").into());
                        }
                        refresh::Publication::Rejected(_)
                            if !channel.current(prepared.document_revision) => {}
                        refresh::Publication::Rejected(error) => {
                            graph.set_refusals(plan.refusals, prepared.document_revision);
                            graph.record_publish_failure(
                                error.to_string(),
                                prepared.batch,
                                prepared.document_revision,
                            );
                        }
                    }
                } else if channel.current(prepared.document_revision) {
                    let no_refusals = plan.refusals.is_empty();
                    if no_refusals
                        && plan.over_limit.is_none()
                        && !channel.record_applied(&prepared.batch)
                    {
                        channel.check()?;
                        return Ok(());
                    }
                    graph.set_refusals(plan.refusals, prepared.document_revision);
                    if let Some(message) = plan.over_limit {
                        graph.record_publish_failure(
                            message,
                            prepared.batch,
                            prepared.document_revision,
                        );
                    }
                }
            }
            status.clip_notice = graph.clip_notice();
            status.clips_waiting = graph.waiting();
            status.clip_refresh_revision = graph.settled_revision();
            if status.clip_notice != last_clip_notice {
                if let Some(message) = &status.clip_notice
                    && let Ok(mut out) = log.lock()
                {
                    out.notice(message.clone());
                }
                last_clip_notice = status.clip_notice.clone();
            }
        }
        // A preference change can retain a ready managed performance without
        // recompiling it or disturbing the transport token.
        status.powered |= input.is_some() && status.mode_hold.get().is_some();
        let score_finished = score_first
            && !status.powered
            && !state.audition_active
            && state.run_token > 1
            && state.transport == blue_host::engine::ScheduledTransport::Parked
            && !state.score_participating;
        status.audition_active = state.audition_active;
        status.results = reports.iter().map(|entry| entry.result.clone()).collect();
        status.observe_state(state);
        if repoll_after_publish {
            continue;
        }
        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        *published.lock().map_err(|_| "Clip observation failed")? = status.clone();
        if confirmation.is_some() {
            thread::park_timeout(Duration::from_millis(16));
            continue;
        }
        if score_finished {
            return session
                .stop()
                .map_err(|error| LauncherError::Failed(error.to_string()));
        }

        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        queue.check()?;
        match next_command(
            pending,
            &mut launches,
            &mut reports,
            refresh_channel.as_deref(),
            &status,
        )? {
            Dispatch::Ready(job) => {
                queue.check()?;
                if cancelled.load(Ordering::Acquire) {
                    return Ok(());
                }
                if let Some(channel) = &refresh_channel {
                    channel.check()?;
                }
                if let LauncherCommand::YieldAudition { token, reply } = &job.command {
                    if !token.load(Ordering::Acquire)
                        && status.audition_fence() == Some((run, job.observed_run))
                        && !queue.has_pending()
                        && input.as_ref().is_some_and(Performer::suspend_if_idle)
                    {
                        drop(session);
                        let _ = reply.try_send(true);
                        return Ok(());
                    }
                    let _ = reply.try_send(false);
                    continue;
                }
                if let LauncherCommand::Audition(score) = job.command {
                    let report = match session.start_shared_audition(&score) {
                        Ok(_) => {
                            status.audition_active = true;
                            Report::applied(job.id)
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if let Ok(mut out) = log.lock() {
                                out.notice(message.clone());
                            }
                            if fatal_audition_error(&error) {
                                return Err(format!("{message} Start playback again.").into());
                            }
                            Report::failed(job.id, message)
                        }
                    };
                    push_report(&mut reports, report)?;
                    continue;
                }
                if matches!(job.command, LauncherCommand::StopAudition)
                    || (matches!(job.command, LauncherCommand::Park) && status.audition_active)
                {
                    let report = match session.stop_shared_audition() {
                        Ok(()) => {
                            status.audition_active = false;
                            Report::applied(job.id)
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if let Ok(mut out) = log.lock() {
                                out.notice(message.clone());
                            }
                            if fatal_audition_error(&error) {
                                return Err(format!("{message} Start playback again.").into());
                            }
                            Report::failed(job.id, message)
                        }
                    };
                    push_report(&mut reports, report)?;
                    continue;
                }
                let initial = job.initial;
                if initial && matches!(job.command, LauncherCommand::Power) {
                    continue;
                }
                if matches!(job.command, LauncherCommand::PlayScore)
                    && let Some(reason) = no_score
                {
                    push_report(&mut reports, Report::failed(job.id, reason.into()))?;
                    continue;
                }
                queue.check()?;
                if job.recall.as_ref().is_some_and(|recall| !recall.send()) {
                    let mut report = Report::applied(job.id);
                    report.result.code = ClipResultCode::Cancelled;
                    push_report(&mut reports, report)?;
                    continue;
                }
                if initial {
                    score_first = matches!(job.command, LauncherCommand::PlayScore);
                }
                let result = if status
                    .state
                    .as_ref()
                    .is_some_and(|s| s.run_token == job.observed_run)
                {
                    submit(
                        &mut session,
                        &status,
                        &reports,
                        graph_state.as_ref(),
                        &job.command,
                    )
                } else {
                    Err(DeliveryError::Fenced)
                };
                let report = match result {
                    Ok(ticket) => {
                        if initial {
                            confirmation = Some(Instant::now() + startup_timeout);
                        }
                        Report::submitted(job.id, ticket)
                    }
                    Err(DeliveryError::Unresolved(_)) if cancelled.load(Ordering::Acquire) => {
                        return Ok(());
                    }
                    Err(DeliveryError::Unresolved(error)) => {
                        return Err(format!("{error} Start playback again.").into());
                    }
                    Err(error) if initial => {
                        return Err(error.to_string().into());
                    }
                    Err(error) => {
                        let message = error.to_string();
                        log.lock()
                            .map_err(|_| "Clip diagnostics failed")?
                            .notice(message.clone());
                        Report::failed(job.id, message)
                    }
                };
                push_report(&mut reports, report)?;
            }
            // The startup job is queued before spawning the worker. An
            // empty inbox and no deferred launches cover cancellation too.
            Dispatch::Idle
                if launches.is_empty()
                    && status
                        .mode_hold
                        .get()
                        .is_some_and(|hold| !hold.load(Ordering::Acquire))
                    && status.audition_fence().is_some()
                    && status.state.as_ref().is_some_and(|s| !s.commands_in_flight)
                    && !queue.has_pending()
                    && input.as_ref().is_some_and(Performer::suspend_if_idle) =>
            {
                break;
            }
            Dispatch::Idle => thread::park_timeout(Duration::from_millis(16)),
            Dispatch::Deferred => continue,
            Dispatch::Disconnected => break,
        }
    }
    if let Some(channel) = &refresh_channel {
        channel.check()?;
    }
    // Session drop joins and reaps the performer before releasing generation.
    Ok(())
}

// A responsive IPC peer need not have a functioning audio thread. Bound
// the entire wait, including otherwise successful polls, then reap the pass.
pub(super) fn check_retirement(
    since: &mut Option<Instant>,
    in_flight: bool,
    now: Instant,
    timeout: Duration,
) -> Result<(), LauncherError> {
    if !in_flight {
        *since = None;
    } else if now.duration_since(*since.get_or_insert(now)) >= timeout {
        return Err("Blue Engine did not consume a Clip command. Start playback again.".into());
    }
    Ok(())
}

pub(super) enum Dispatch {
    Ready(Job),
    Deferred,
    Idle,
    Disconnected,
}

pub(super) struct DeferredLaunch {
    pub(super) job: Job,
    // A Track Stop may arrive before newly authored or moved clips have
    // bindings. Resolve intersections only against the accepted graph.
    pub(super) stopped_tracks: std::collections::BTreeSet<u32>,
}

impl DeferredLaunch {
    fn stopped(&self, status: &LauncherStatus) -> bool {
        let LauncherCommand::Scene { changes, .. } = &self.job.command else {
            return false;
        };
        changes.iter().any(|change| match change {
            LauncherChange::Play { clip_id, .. } => status.bindings.iter().any(|binding| {
                binding.clip_id == *clip_id && self.stopped_tracks.contains(&binding.track_key)
            }),
            LauncherChange::Stop(track) => self.stopped_tracks.contains(track),
        })
    }
}

fn cancel_launch(reports: &mut VecDeque<Report>, id: u64) -> Result<(), LauncherError> {
    let mut report = Report::applied(id);
    report.result.code = ClipResultCode::Cancelled;
    push_report(reports, report)
}

/// Hold only launches until the engine has accepted (or refused) the edited
/// graph. Keep polling the engine and servicing Stop even during fenced retries.
pub(super) fn next_command(
    pending: &Receiver<Job>,
    launches: &mut VecDeque<DeferredLaunch>,
    reports: &mut VecDeque<Report>,
    refresh: Option<&ClipRefreshChannel>,
    status: &LauncherStatus,
) -> Result<Dispatch, LauncherError> {
    // Admission can precede the first snapshot showing the new pending
    // or applied members. Keep the inbox intact until that audio boundary.
    // Retirement does not wait for a quantized crossing.
    if status
        .state
        .as_ref()
        .is_some_and(|state| state.commands_in_flight)
    {
        return Ok(Dispatch::Idle);
    }
    let waiting =
        || refresh.is_some_and(|channel| channel.requested() > status.clip_refresh_revision);
    if let Some(launch) = launches.pop_front_if(|launch| {
        refresh.is_some_and(|channel| channel.cancelled_launch(launch.job.id))
    }) {
        cancel_launch(reports, launch.job.id)?;
        return Ok(Dispatch::Deferred);
    }
    // Stop may have queued during synchronous publication. Inspect the inbox
    // before releasing any deferred launch, adding later plays to the tail.
    let job = match pending.try_recv() {
        Ok(job) => job,
        Err(TryRecvError::Empty) => {
            if !waiting()
                && let Some(launch) = launches.pop_front()
            {
                if launch.job.stale_targets(status) || launch.stopped(status) {
                    cancel_launch(reports, launch.job.id)?;
                    return Ok(Dispatch::Deferred);
                }
                return Ok(Dispatch::Ready(launch.job));
            }
            return Ok(Dispatch::Idle);
        }
        Err(TryRecvError::Disconnected) => return Ok(Dispatch::Disconnected),
    };
    // The worker can be ahead of the last GPUI poll. Never let an old
    // Stop mark or remove another request before checking its ownership.
    if job.stale_targets(status) {
        cancel_launch(reports, job.id)?;
        return Ok(Dispatch::Deferred);
    }
    if matches!(&job.command, LauncherCommand::Scene { changes, .. }
        if changes.iter().any(|change| matches!(change, LauncherChange::Play { .. })))
        // A Play and its Stop can both enter the inbox during a synchronous
        // publish. Drain controls before releasing even the first such Play.
        && refresh.is_some()
    {
        if launches.len() == REQUESTS {
            push_report(
                reports,
                Report::failed(job.id, "Too many Clip launches waiting for edits.".into()),
            )?;
        } else {
            launches.push_back(DeferredLaunch {
                job,
                stopped_tracks: Default::default(),
            });
        }
        return Ok(Dispatch::Deferred);
    }
    // Commands that silence a pending launch must not be overtaken by it later.
    for index in (0..launches.len()).rev() {
        let prior = &mut launches[index];
        let cancels = match &job.command {
            LauncherCommand::Park | LauncherCommand::StopAll(_) => true,
            LauncherCommand::StopClip(id) => {
                matches!(&prior.job.command, LauncherCommand::Scene { changes, .. }
                if changes.iter().any(|change| matches!(change, LauncherChange::Play { clip_id, .. } if clip_id == id)))
            }
            LauncherCommand::Scene { changes, .. } => {
                for change in changes {
                    if let LauncherChange::Stop(track) = change {
                        prior.stopped_tracks.insert(*track);
                    }
                }
                false
            }
            _ => false,
        };
        if cancels {
            cancel_launch(reports, prior.job.id)?;
            launches.remove(index);
        }
    }
    Ok(Dispatch::Ready(job))
}

pub(super) fn refuse_score(
    published: &Mutex<LauncherStatus>,
    reason: &str,
) -> Result<(), LauncherError> {
    let mut status = published.lock().map_err(|_| "Clip observation failed")?;
    status.score_refused = Some(reason.to_owned());
    Ok(())
}

/// Answer a job that this session cannot carry out.
pub(super) fn refuse_job(
    published: &Mutex<LauncherStatus>,
    reports: &mut VecDeque<Report>,
    job: Job,
    reason: &str,
) -> Result<(), LauncherError> {
    let report = match job.command {
        // Input is already powered.
        LauncherCommand::Power => Report::applied(job.id),
        _ if job.recall.as_ref().is_some_and(|recall| !recall.wanted()) => {
            let mut report = Report::applied(job.id);
            report.result.code = ClipResultCode::Cancelled;
            report
        }
        _ => Report::failed(job.id, reason.to_owned()),
    };
    push_report(reports, report)?;
    let mut status = published.lock().map_err(|_| "Clip observation failed")?;
    status.results = reports.iter().map(|entry| entry.result.clone()).collect();
    Ok(())
}

pub(super) struct Report {
    ticket: Option<ClipTicket>,
    pub(super) result: LauncherResult,
}

impl Report {
    fn submitted(request: u64, ticket: ClipTicket) -> Self {
        Self {
            ticket: Some(ticket),
            result: LauncherResult {
                request,
                native_id: Some(ticket.id()),
                code: ClipResultCode::Reserved,
                message: None,
            },
        }
    }

    pub(super) fn applied(request: u64) -> Self {
        Self {
            ticket: None,
            result: LauncherResult {
                request,
                native_id: None,
                code: ClipResultCode::Applied,
                message: None,
            },
        }
    }

    pub(super) fn failed(request: u64, message: String) -> Self {
        Self {
            ticket: None,
            result: LauncherResult {
                request,
                native_id: None,
                code: ClipResultCode::Rejected,
                message: Some(message),
            },
        }
    }
}

fn push_report(reports: &mut VecDeque<Report>, report: Report) -> Result<(), LauncherError> {
    if reports.len() == REPORTS
        && let Some(index) = reports.iter().position(|entry| finished(entry.result.code))
    {
        reports.remove(index);
    }
    if reports.len() == REPORTS {
        return Err("Too many unsettled Clip requests. Start playback again.".into());
    }
    reports.push_back(report);
    Ok(())
}

fn fatal_audition_error(error: &EngineError) -> bool {
    !matches!(
        error,
        EngineError::InvalidInput(_)
            | EngineError::UnsupportedCapability(_)
            | EngineError::Rejected { .. }
    )
}

fn startup_instruments(csd: &str) -> Vec<u32> {
    let body = csd
        .split_once("<CsInstruments>")
        .map(|(_, rest)| rest)
        .unwrap_or(csd);
    let body = body
        .split_once("</CsInstruments>")
        .map(|(orc, _)| orc)
        .unwrap_or(body);
    let mut ids = Vec::new();
    for line in body.lines() {
        let code = line.split(';').next().unwrap_or("").trim();
        let Some(rest) = code.strip_prefix("instr") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        for token in rest.split(',') {
            if let Ok(id) = token.trim().parse::<u32>()
                && id > 0
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    ids.sort_unstable();
    ids
}

fn observe(reports: &mut VecDeque<Report>, state: &ClipSessionState, log: &Log) {
    for entry in reports
        .iter_mut()
        .filter(|entry| !finished(entry.result.code))
    {
        let Some(id) = entry.result.native_id else {
            continue;
        };
        let proof = state
            .effects
            .iter()
            .map(|effect| &effect.receipt)
            .chain(&state.results)
            .find(|proof| proof.command_id == id);
        if let Some(proof) = proof {
            entry.result.code = proof.code;
            if matches!(
                proof.code,
                ClipResultCode::Missed
                    | ClipResultCode::Rejected
                    | ClipResultCode::Stale
                    | ClipResultCode::Expired
                    | ClipResultCode::Unavailable
            ) {
                let message = format!("Clip request {}: {:?}.", entry.result.request, proof.code);
                if let Ok(mut output) = log.lock() {
                    output.notice(message.clone());
                }
                entry.result.message = Some(message);
            }
        }
    }
}

fn submit(
    session: &mut EngineSession,
    status: &LauncherStatus,
    reports: &VecDeque<Report>,
    graph: Option<&ClipGraphState>,
    command: &LauncherCommand,
) -> Result<ClipTicket, DeliveryError> {
    let observed = || status.state.clone().ok_or(DeliveryError::Fenced);
    let bind = |id: &str| {
        status
            .bindings
            .iter()
            .find(|binding| binding.clip_id == id)
            .ok_or_else(|| {
                DeliveryError::InvalidInput(format!(
                    "Clip {id} is unavailable in this performance. Play again to hear it."
                ))
            })
    };
    match command {
        LauncherCommand::Scene { changes, grid } => {
            let changes = changes
                .iter()
                .map(|change| match change {
                    LauncherChange::Play { clip_id, entry } => {
                        if let Some(reason) = graph.and_then(|g| g.launch_refusal(clip_id)) {
                            return Err(DeliveryError::InvalidInput(reason.to_owned()));
                        }
                        let LauncherBinding {
                            track_key,
                            instance_id,
                            ..
                        } = bind(clip_id)?;
                        Ok(ClipChange {
                            track_key: *track_key,
                            source: ClipSource::Clip(*instance_id),
                            entry: *entry,
                        })
                    }
                    LauncherChange::Stop(track_key) => Ok(ClipChange {
                        track_key: *track_key,
                        source: ClipSource::Stopped,
                        entry: ClipEntry::FromStart,
                    }),
                })
                .collect::<Result<Vec<_>, DeliveryError>>()?;
            session.reserve_observed_clip_changes(changes, *grid, observed()?)
        }
        LauncherCommand::StopClip(id) => {
            if let Some((track_key, instance_id)) = graph
                .zip(status.state.as_deref())
                .and_then(|(graph, state)| graph.sounding_instance_for(id, state))
            {
                session.stop_observed_clip(track_key, instance_id, observed()?)
            } else {
                let binding = bind(id)?;
                session.stop_observed_clip(binding.track_key, binding.instance_id, observed()?)
            }
        }
        LauncherCommand::StopAll(grid) => session.stop_all_clips(*grid),
        LauncherCommand::Power
        | LauncherCommand::YieldAudition { .. }
        | LauncherCommand::Audition(_)
        | LauncherCommand::StopAudition => Err(DeliveryError::Fenced),
        LauncherCommand::PlayScore => session.play_shared_score(),
        LauncherCommand::Pause | LauncherCommand::Resume | LauncherCommand::Park => {
            let run = status
                .state
                .as_ref()
                .ok_or(DeliveryError::Fenced)?
                .run_token;
            match command {
                LauncherCommand::Pause => session.pause_shared_score(run),
                LauncherCommand::Resume => session.resume_shared_score(run),
                _ => session.park_shared_score(run),
            }
        }
        LauncherCommand::Return(tracks, grid) => session.reserve_observed_clip_changes(
            tracks
                .iter()
                .map(|&track_key| ClipChange {
                    track_key,
                    source: ClipSource::Score,
                    entry: ClipEntry::FromStart,
                })
                .collect(),
            *grid,
            observed()?,
        ),
        LauncherCommand::Seek(beat) => session.seek_shared_score(*beat),
        LauncherCommand::Loop(range) => session.set_shared_loop(*range),
        LauncherCommand::Cancel(request) | LauncherCommand::CancelTrack(request, _) => {
            let ticket = reports
                .iter()
                .find(|entry| entry.result.request == *request && !finished(entry.result.code))
                .and_then(|entry| entry.ticket)
                .ok_or(DeliveryError::Fenced)?;
            if let LauncherCommand::CancelTrack(_, track) = command {
                session.cancel_clip_track(&ticket, *track)
            } else {
                session.cancel_clips(&ticket)
            }
        }
    }
}
