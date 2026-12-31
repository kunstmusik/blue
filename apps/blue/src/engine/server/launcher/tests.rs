mod orchestra;
mod saved;
mod shared_gain;
use super::admission::channel_with_recall;
use super::preparation::{
    capture_config, powered_admission, prepare_mixer_clips, score_routing, shared_inserts,
    shared_routing,
};
use super::worker::{
    DeferredLaunch, Dispatch, Report, admit_shared_layout, check_retirement, next_command, perform,
    performer, refuse_job, refuse_score, shared_bank, try_voice,
};
use super::*;

const FIXTURE: &str =
    include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");

fn document() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(FIXTURE, "launcher.blue", "launcher-worker");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn pending_play(recall: Arc<Recall>) -> (Handle, Job) {
    let (mut handle, jobs, request) = channel_with_recall(
        &document(),
        (LauncherCommand::PlayScore, Some(recall.clone())),
        false,
    );
    handle.for_play = Some(PendingPlay {
        run: handle.latest.run,
        request,
        recall,
    });
    (handle, jobs.try_recv().unwrap())
}

#[test]
fn a_failed_refresh_disallows_cached_refusal_and_new_commands() {
    let recall = Recall::new(Arc::new(|| true));
    let (mut handle, job) = pending_play(recall.clone());
    let channel = ClipRefreshChannel::new(Arc::default());
    handle.refresher = Some(ClipRefresher::spawn(channel).unwrap());
    refuse_score(&handle.published, "no events").unwrap();
    refuse_job(&handle.published, &mut VecDeque::new(), job, "no events").unwrap();
    handle.refresh();
    assert!(handle.check_health().is_ok());
    handle.refresher.as_ref().unwrap().fail();
    assert!(handle.take_fallback().is_none());
    assert!(recall.recall());
    assert!(
        handle
            .queue(&document(), LauncherCommand::PlayScore)
            .unwrap_err()
            .contains("Clip refresh failed")
    );
}

#[test]
fn only_an_unsent_matching_refusal_can_claim_fallback_once() {
    let recall = Recall::new(Arc::new(|| true));
    let (mut handle, job) = pending_play(recall.clone());
    let run = handle.latest.run;
    let request = job.id;
    refuse_score(&handle.published, "no events").unwrap();
    handle.refresh();
    assert!(handle.take_fallback().is_none());
    handle
        .latest
        .results
        .push(Report::failed(next_run(), "unrelated".into()).result);
    assert!(handle.take_fallback().is_none());

    let mut reports = VecDeque::new();
    refuse_job(&handle.published, &mut reports, job, "no events").unwrap();
    handle.published.lock().unwrap().run = next_run();
    handle.refresh();
    assert_eq!(handle.latest.run, run);
    assert!(handle.take_fallback().is_none());
    handle.published.lock().unwrap().run = run;
    handle.refresh();
    let (claimed, gate) = handle.take_fallback().unwrap();
    assert_eq!(claimed, run);
    assert!(Arc::ptr_eq(&gate, &recall.gate));
    assert!(recall.matches_fallback(run, request));
    assert!(!recall.matches_fallback(run, request + 1));
    assert!(!recall.matches_fallback(run + 1, request));
    assert!(handle.take_fallback().is_none());
    assert!(!recall.send());
    assert!(!recall.recall());
}

#[test]
fn a_worker_fault_after_dispatch_cannot_reopen_the_command() {
    let recall = Recall::new(Arc::new(|| true));
    let (mut handle, job) = pending_play(recall.clone());
    let request = job.id;
    let worker = job.recall.unwrap();
    assert!(
        thread::spawn(move || {
            assert!(worker.send());
            panic!("lost launcher reply");
        })
        .join()
        .is_err()
    );
    assert!(!recall.recall());
    assert!(!recall.send());
    handle.latest.score_refused = Some("late refusal".into());
    handle.latest.results = vec![Report::failed(request, "late refusal".into()).result];
    assert!(handle.take_fallback().is_none());
    assert!(!recall.matches_fallback(handle.latest.run, request));
}

#[test]
fn poisoned_permission_or_status_never_authorizes_a_dispatch() {
    let permission = Arc::new(Mutex::new(true));
    let guard = permission.clone();
    let recall = Recall::new(Arc::new(move || guard.lock().is_ok_and(|p| *p)));
    assert!(
        thread::spawn(move || {
            let _permission = permission.lock().unwrap();
            panic!("permission unavailable");
        })
        .join()
        .is_err()
    );
    assert!(!recall.send());
    assert!(recall.recall());

    let recall = Recall::new(Arc::new(|| true));
    let (mut handle, job) = pending_play(recall.clone());
    refuse_score(&handle.published, "no events").unwrap();
    refuse_job(&handle.published, &mut VecDeque::new(), job, "no events").unwrap();
    handle.refresh();
    let published = handle.published.clone();
    assert!(
        thread::spawn(move || {
            let _status = published.lock().unwrap();
            panic!("failed publication");
        })
        .join()
        .is_err()
    );
    assert!(handle.take_fallback().is_none());
    assert!(handle.for_play.is_none());
    assert!(!recall.send());
    assert!(recall.recall());
}

#[test]
fn an_acknowledged_join_or_prior_cancellation_precludes_fallback() {
    for applied in [true, false] {
        let recall = Recall::new(Arc::new(|| true));
        let (mut handle, job) = pending_play(recall.clone());
        handle.latest.score_refused = Some("unrelated refusal".into());
        handle.latest.results = if applied {
            vec![Report::applied(job.id).result]
        } else {
            assert!(recall.recall());
            vec![Report::failed(job.id, "no events".into()).result]
        };
        assert!(handle.take_fallback().is_none());
        assert!(handle.for_play.is_none());
    }
}

#[test]
fn a_session_without_a_clip_transport_answers_every_job() {
    let published = Mutex::new(channel(&document(), LauncherCommand::Power).0.latest);
    let mut reports = VecDeque::new();
    let jobs = [launch(), LauncherCommand::PlayScore, LauncherCommand::Power];
    for (id, command) in (1..).zip(jobs) {
        let job = Job {
            initial: false,
            targets: None,
            recall: None,
            id,
            observed_run: 0,
            command,
        };
        refuse_job(&published, &mut reports, job, "No Clips.").unwrap();
    }
    let results = published.lock().unwrap().results.clone();
    let codes: Vec<_> = results.iter().map(|r| (r.request, r.code)).collect();
    assert_eq!(
        codes,
        [
            (1, ClipResultCode::Rejected),
            (2, ClipResultCode::Rejected),
            (3, ClipResultCode::Applied),
        ]
    );
    assert_eq!(results[0].message.as_deref(), Some("No Clips."));
}

fn launch() -> LauncherCommand {
    LauncherCommand::Scene {
        changes: vec![LauncherChange::Play {
            clip_id: "low".into(),
            entry: ClipEntry::FromStart,
        }],
        grid: ClipGrid::Immediate,
    }
}

fn observe_run(handle: &mut Handle, run_token: u64) {
    handle.latest.state = Some(Arc::new(ClipSessionState {
        frame: 0,
        run_token,
        beat: 0.,
        pass: 0,
        applied_revision: handle.latest.revision,
        applied_wire_revision: u64::from(handle.latest.revision) + 1,
        limits: blue_host::engine::ClipLimits::default(),
        retained_clips: vec![],
        commands_in_flight: false,
        sample_rate: 48_000.,
        ksmps: 64,
        transport: blue_host::engine::ScheduledTransport::Parked,
        score_participating: false,
        audition_active: false,
        loop_range: None,
        tracks: vec![],
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }));
}

#[test]
fn retirement_timeout_spans_successful_polls_but_not_quantized_waits() {
    let mut since = None;
    let start = Instant::now();
    let bound = Duration::from_secs(2);
    let mut poll =
        |ms, busy| check_retirement(&mut since, busy, start + Duration::from_millis(ms), bound);
    assert!(poll(0, true).is_ok());
    assert!(poll(1900, true).is_ok());
    assert!(poll(1999, false).is_ok());
    assert!(poll(5000, false).is_ok());
    assert!(poll(5010, true).is_ok());
    assert!(poll(7009, true).is_ok());
    assert!(poll(7010, true).is_err());
}

#[test]
fn worker_waits_for_consumption_before_a_fast_stop_or_cancellation() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 1);
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    state.transport = ScheduledTransport::Playing;
    state.tracks.push(blue_host::engine::ClipTrackState {
        track_key: 1,
        source: ClipSource::Clip(11),
        pending: None,
        phase_frames: None,
    });
    handle.latest.bindings = Arc::from([LauncherBinding {
        clip_id: "low".into(),
        track_key: 1,
        instance_id: 11,
        retained_instances: Arc::from([]),
    }]);
    let old = handle
        .queue(&doc, LauncherCommand::StopClip("low".into()))
        .unwrap();
    let mut reports = VecDeque::new();
    let mut launches = VecDeque::new();
    let mut worker = handle.latest.clone();
    observe_run(&mut handle, 1);
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    state.transport = ScheduledTransport::Playing;
    state.tracks = worker.state.as_ref().unwrap().tracks.clone();
    state.commands_in_flight = true;
    let next = |reports: &mut VecDeque<Report>,
                launches: &mut VecDeque<DeferredLaunch>,
                status: &LauncherStatus| {
        next_command(&pending, launches, reports, None, status).unwrap()
    };
    assert!(matches!(
        next(&mut reports, &mut launches, &handle.latest),
        Dispatch::Idle
    ));
    assert!(reports.is_empty());
    Arc::make_mut(&mut worker.activations).insert(1, (64, 1));
    assert!(matches!(
        next(&mut reports, &mut launches, &worker),
        Dispatch::Deferred
    ));
    assert_eq!(reports[0].result.request, old);
    assert_eq!(reports[0].result.code, ClipResultCode::Cancelled);

    // A pending launch on another Track is not an unconsumed command.
    handle.latest.activations = worker.activations.clone();
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    state.commands_in_flight = false;
    state.tracks.push(blue_host::engine::ClipTrackState {
        track_key: 2,
        source: ClipSource::Score,
        pending: Some(blue_host::engine::ClipPending {
            command_id: 22,
            source: ClipSource::Clip(12),
            crossing: None,
        }),
        phase_frames: None,
    });
    handle.latest.results.push(LauncherResult {
        request: 9,
        native_id: Some(22),
        code: ClipResultCode::Reserved,
        message: None,
    });
    let stop = handle
        .queue(&doc, LauncherCommand::StopClip("low".into()))
        .unwrap();
    let cancel = handle
        .queue(&doc, LauncherCommand::CancelTrack(9, 2))
        .unwrap();
    for expected in [stop, cancel] {
        assert!(
            matches!(next(&mut reports, &mut launches, &handle.latest), Dispatch::Ready(job) if job.id == expected)
        );
    }
}

#[test]
fn worker_checks_activations_before_stopping_or_releasing_a_deferred_scene() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 1);
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    state.transport = ScheduledTransport::Playing;
    state.tracks.push(blue_host::engine::ClipTrackState {
        track_key: 1,
        source: ClipSource::Clip(11),
        pending: None,
        phase_frames: None,
    });
    handle.latest.bindings = Arc::from([LauncherBinding {
        clip_id: "low".into(),
        track_key: 1,
        instance_id: 11,
        retained_instances: Arc::from([]),
    }]);
    let mut worker = handle.latest.clone();
    let refresh = ClipRefreshChannel::new(Arc::default());
    let mut launches = VecDeque::new();
    let mut reports = VecDeque::new();
    let next = |launches: &mut VecDeque<DeferredLaunch>,
                reports: &mut VecDeque<Report>,
                status: &LauncherStatus| {
        next_command(&pending, launches, reports, Some(&refresh), status).unwrap()
    };
    // First defer on the old activation, then let only the worker observe a relaunch.
    let old = handle.queue(&doc, launch()).unwrap();
    assert!(matches!(
        next(&mut launches, &mut reports, &worker),
        Dispatch::Deferred
    ));
    Arc::make_mut(&mut worker.activations).insert(1, (128, 0));
    assert!(matches!(
        next(&mut launches, &mut reports, &worker),
        Dispatch::Deferred
    ));
    assert_eq!(reports.back().unwrap().result.request, old);
    assert!(launches.is_empty());

    // An older panel cannot remove or mark a newer deferred launch.
    let stale = handle.latest.clone();
    handle.latest = worker.clone();
    let fresh = handle.queue(&doc, launch()).unwrap();
    assert!(matches!(
        next(&mut launches, &mut reports, &worker),
        Dispatch::Deferred
    ));
    handle.latest = stale;
    for command in [
        LauncherCommand::StopClip("low".into()),
        LauncherCommand::Scene {
            changes: vec![LauncherChange::Stop(1)],
            grid: ClipGrid::Immediate,
        },
        launch(),
        LauncherCommand::Return(vec![1], ClipGrid::Immediate),
    ] {
        let id = handle.queue(&doc, command).unwrap();
        assert!(matches!(
            next(&mut launches, &mut reports, &worker),
            Dispatch::Deferred
        ));
        assert_eq!(reports.back().unwrap().result.request, id);
        assert_eq!(
            reports.back().unwrap().result.code,
            ClipResultCode::Cancelled
        );
        assert_eq!(launches.len(), 1);
        assert!(launches[0].stopped_tracks.is_empty());
    }
    assert!(
        matches!(next(&mut launches, &mut reports, &worker), Dispatch::Ready(job) if job.id == fresh)
    );
    handle.latest = worker.clone();
    Arc::make_mut(&mut worker.activations).insert(2, (192, 0));
    let stop = handle
        .queue(&doc, LauncherCommand::StopClip("low".into()))
        .unwrap();
    assert!(
        matches!(next(&mut launches, &mut reports, &worker), Dispatch::Ready(job) if job.id == stop)
    );
}

#[test]
fn a_partial_scene_cancel_invalidates_escape_but_not_the_surviving_track_stop() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 1);
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    // Track-local cancellation runs during playback. A parked launch
    // serializes transport commands until the first receipt arrives.
    state.transport = ScheduledTransport::Playing;
    state.tracks = [1, 2]
        .map(|key| blue_host::engine::ClipTrackState {
            track_key: key,
            source: ClipSource::Score,
            pending: Some(blue_host::engine::ClipPending {
                command_id: 31,
                source: ClipSource::Stopped,
                crossing: None,
            }),
            phase_frames: None,
        })
        .into();
    handle.latest.results.push(LauncherResult {
        request: 19,
        native_id: Some(31),
        code: ClipResultCode::Reserved,
        message: None,
    });
    let tracks = state.tracks.clone();
    let escape = handle.queue(&doc, LauncherCommand::Cancel(19)).unwrap();
    let scoped = handle
        .queue(&doc, LauncherCommand::CancelTrack(19, 2))
        .unwrap();
    observe_run(&mut handle, 1);
    let later = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    later.transport = ScheduledTransport::Playing;
    later.tracks = tracks;
    later.tracks[0].pending = None;
    let mut reports = VecDeque::new();
    let mut launches = VecDeque::new();
    let mut next =
        || next_command(&pending, &mut launches, &mut reports, None, &handle.latest).unwrap();
    assert!(matches!(next(), Dispatch::Deferred));
    assert!(matches!(next(), Dispatch::Ready(job) if job.id == scoped));
    assert_eq!(reports.back().unwrap().result.request, escape);
}

#[test]
fn synth_refresh_waits_for_every_remaining_track_after_consumption() {
    use blue_host::engine::{ClipPending, ClipTrackState};

    let (mut handle, _rx, _) = channel(&document(), LauncherCommand::Power);
    observe_run(&mut handle, 4);
    let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
    state.transport = ScheduledTransport::Playing;
    state.tracks = [1, 2]
        .into_iter()
        .map(|track_key| ClipTrackState {
            track_key,
            source: ClipSource::Clip(u64::from(track_key)),
            pending: None,
            phase_frames: None,
        })
        .collect();
    for source in [ClipSource::Clip(2), ClipSource::Score, ClipSource::Stopped] {
        state.commands_in_flight = true;
        assert!(!can_refresh_clips(state));
        state.commands_in_flight = false;
        // Track 1 was cancelled. Track 2 still owns the crossing.
        state.tracks[1].pending = Some(ClipPending {
            command_id: 8,
            source,
            crossing: None,
        });
        assert!(!can_refresh_clips(state));
        state.tracks[1].pending = None;
        assert!(can_refresh_clips(state));
    }
}

#[test]
fn confirmed_transport_controls_are_serialized_and_fenced() {
    let doc = document();
    let (mut handle, rx, _) = channel(&doc, LauncherCommand::Power);
    rx.recv().unwrap();
    observe_run(&mut handle, 4);
    assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
    Arc::get_mut(handle.latest.state.as_mut().unwrap())
        .unwrap()
        .transport = ScheduledTransport::Playing;
    let id = handle.queue(&doc, LauncherCommand::Pause).unwrap();
    assert_eq!(rx.recv().unwrap().observed_run, 4);
    assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
    assert!(handle.queue(&doc, LauncherCommand::Resume).is_err());
    let mut snapshot = handle.latest.clone();
    snapshot.results.push(LauncherResult {
        request: id,
        native_id: Some(6),
        code: ClipResultCode::Applied,
        message: None,
    });
    let mut state = snapshot.state.take().unwrap();
    drop(handle.latest.state.take());
    Arc::get_mut(&mut state).unwrap().transport = ScheduledTransport::Paused;
    snapshot.state = Some(state);
    *handle.published.lock().unwrap() = snapshot;
    handle.refresh();
    assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
    assert!(handle.queue(&doc, launch()).is_err());
    assert!(
        handle
            .queue(&doc, LauncherCommand::Return(vec![1], ClipGrid::Immediate))
            .is_err()
    );
    assert!(handle.queue(&doc, LauncherCommand::Resume).is_ok());
    assert_eq!(rx.recv().unwrap().observed_run, 4);
}

#[test]
fn launcher_admission_requires_a_run_and_first_rejection_is_terminal() {
    let mut report = LauncherResult {
        request: 1,
        native_id: Some(1),
        code: ClipResultCode::Ready,
        message: None,
    };
    assert_eq!(confirm_start(&report, 0, true), Ok(false));
    assert!(confirm_start(&report, 0, false).is_err());
    report.code = ClipResultCode::Applied;
    assert!(confirm_start(&report, 0, true).is_err());
    assert_eq!(confirm_start(&report, 1, true), Ok(true));
    report.code = ClipResultCode::Rejected;
    report.message = Some("Block preflight rejected the first request.".into());
    assert_eq!(
        confirm_start(&report, 0, true),
        Err(report.message.clone().unwrap())
    );
}

#[test]
fn powered_fallback_requires_a_definite_capability_refusal() {
    let cancelled = AtomicBool::new(false);
    let refusal = || Err(LauncherError::Unavailable("no Clip feedback".into()));
    assert!(matches!(
        powered_admission(refusal(), &cancelled),
        Ok(Some(_))
    ));
    assert!(matches!(powered_admission(Ok(()), &cancelled), Ok(None)));
    assert!(powered_admission(Err(LauncherError::Failed("timeout".into())), &cancelled).is_err());
    cancelled.store(true, Ordering::Release);
    assert!(powered_admission(refusal(), &cancelled).is_err());
}

#[test]
fn active_managed_run_can_park_immediately_after_a_mode_change() {
    let doc = document();
    for transport in [ScheduledTransport::Playing, ScheduledTransport::Paused] {
        let (mut handle, pending, _) = channel(&doc, launch());
        let request = pending.try_recv().unwrap().id;
        let before = handle.latest.clone();
        handle.latest.sync_mode_hold(true, false);
        assert!(before.mode_hold.get().is_none());
        observe_run(&mut handle, 1);
        Arc::get_mut(handle.latest.state.as_mut().unwrap())
            .unwrap()
            .transport = transport;
        handle.latest.sync_mode_hold(true, false);
        assert!(before.mode_hold.get().is_none());
        let _worker = Performer::new(handle.latest.input.clone());
        let mut initial = Report::applied(request).result;
        for code in [ClipResultCode::Reserved, ClipResultCode::Ready] {
            initial.code = code;
            assert!(!handle.latest.observe_start(&initial, 1, true).unwrap());
            handle.latest.sync_mode_hold(true, false);
            assert!(before.mode_hold.get().is_none());
        }
        initial.code = ClipResultCode::Applied;
        assert!(handle.latest.observe_start(&initial, 1, true).unwrap());
        handle.latest.sync_mode_hold(false, true);
        assert!(before.mode_hold.get().is_none());
        handle.latest.sync_mode_hold(true, false);
        let hold = before.mode_hold.get().unwrap();
        assert!(hold.load(Ordering::Acquire));
        handle.queue(&doc, LauncherCommand::Park).unwrap();
        let park = pending.try_recv().unwrap();
        assert!(matches!(park.command, LauncherCommand::Park));
        assert_eq!(park.observed_run, 1);
        handle.latest.sync_mode_hold(false, true);
        assert!(hold.load(Ordering::Acquire));
        handle.latest.sync_mode_hold(false, false);
        assert!(!hold.load(Ordering::Acquire));
        let (replacement, _, _) = channel(&doc, launch());
        assert!(replacement.latest.mode_hold.get().is_none());
    }
}

#[test]
fn mode_stop_follows_the_first_score_or_scene_onto_its_confirmed_token() {
    let doc = document();
    for first in [LauncherCommand::PlayScore, launch()] {
        let (mut handle, pending, id) = channel_with_recall(&doc, (first, None), true);
        assert_eq!(pending.try_recv().unwrap().id, id);
        let _worker = Performer::new(handle.latest.input.clone());
        handle.latest.powered = true;
        observe_run(&mut handle, 0);
        *handle.published.lock().unwrap() = handle.latest.clone();
        handle.refresh();
        assert_eq!(handle.transport_request, Some(id));
        handle.queue(&doc, LauncherCommand::Park).unwrap();
        handle.refresh();
        assert!(pending.try_recv().is_err());

        observe_run(&mut handle, 1);
        Arc::get_mut(handle.latest.state.as_mut().unwrap())
            .unwrap()
            .transport = ScheduledTransport::Playing;
        handle.latest.results.push(Report::applied(id).result);
        *handle.published.lock().unwrap() = handle.latest.clone();
        handle.refresh();
        let park = pending.try_recv().unwrap();
        assert!(matches!(park.command, LauncherCommand::Park));
        assert_eq!(park.observed_run, 1);
    }

    let (mut handle, _, _) = channel_with_recall(&doc, (LauncherCommand::PlayScore, None), true);
    handle.published.lock().unwrap().ordinary = true;
    handle.refresh();
    assert!(handle.transport_request.is_none());
}

#[test]
fn mode_stop_cancels_a_deferred_first_scene_without_fencing_replay_or_release() {
    let doc = document();
    for replay in [false, true] {
        let (mut handle, pending, id) = channel_with_recall(&doc, (launch(), None), true);
        let refresh = ClipRefreshChannel::new(Arc::default());
        handle.refresher = Some(ClipRefresher::spawn(refresh.clone()).unwrap());
        let worker = Performer::new(handle.latest.input.clone());
        handle.latest.powered = true;
        observe_run(&mut handle, 0);
        let mut reports = VecDeque::new();
        let mut launches = VecDeque::new();
        let next = |launches: &mut VecDeque<DeferredLaunch>,
                    reports: &mut VecDeque<Report>,
                    status: &LauncherStatus| {
            next_command(&pending, launches, reports, Some(&refresh), status).unwrap()
        };
        assert!(matches!(
            next(&mut launches, &mut reports, &handle.latest),
            Dispatch::Deferred
        ));
        assert!(launches[0].job.initial);
        handle.queue(&doc, LauncherCommand::Park).unwrap();
        assert!(matches!(
            next(&mut launches, &mut reports, &handle.latest),
            Dispatch::Deferred
        ));
        assert_eq!(reports[0].result.request, id);
        assert_eq!(reports[0].result.code, ClipResultCode::Cancelled);
        handle.latest.results.push(reports[0].result.clone());
        *handle.published.lock().unwrap() = handle.latest.clone();
        handle.refresh();
        assert!(handle.transport_request.is_none() && !handle.park_after_request);
        assert!(launches.is_empty());
        if replay {
            let retry = handle.queue(&doc, launch()).unwrap();
            assert!(matches!(
                next(&mut launches, &mut reports, &handle.latest),
                Dispatch::Deferred
            ));
            assert!(matches!(next(&mut launches, &mut reports, &handle.latest),
                Dispatch::Ready(job) if !job.initial && job.id == retry));
        } else {
            handle
                .latest
                .mode_hold
                .get()
                .unwrap()
                .store(false, Ordering::Release);
            assert!(matches!(
                next(&mut launches, &mut reports, &handle.latest),
                Dispatch::Idle
            ));
            assert!(handle.latest.audition_fence().is_some());
            assert!(worker.suspend_if_idle());
        }
    }
}

#[test]
fn powered_parked_owner_accepts_a_first_launch_only_after_readiness() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 0);
    assert!(handle.queue(&doc, launch()).is_err());
    assert!(handle.queue(&doc, LauncherCommand::PlayScore).is_err());
    let _worker = Performer::new(handle.latest.input.clone());
    assert!(
        handle
            .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
            .is_err()
    );
    handle.queue(&doc, LauncherCommand::PlayScore).unwrap();
    assert_eq!(pending.try_recv().unwrap().observed_run, 0);
    assert!(handle.queue(&doc, launch()).is_err());
    handle.queue(&doc, LauncherCommand::Park).unwrap();
    assert!(pending.try_recv().is_err());
    let start = handle.transport_request.unwrap();
    observe_run(&mut handle, 1);
    Arc::get_mut(handle.latest.state.as_mut().unwrap())
        .unwrap()
        .transport = ScheduledTransport::Playing;
    handle.latest.results.push(LauncherResult {
        request: start,
        native_id: Some(10),
        code: ClipResultCode::Applied,
        message: None,
    });
    *handle.published.lock().unwrap() = handle.latest.clone();
    handle.refresh();
    let stop = pending.try_recv().unwrap();
    assert!(matches!(stop.command, LauncherCommand::Park));
    assert_eq!(stop.observed_run, 1);
    handle.queue(&doc, LauncherCommand::Park).unwrap();
    assert!(pending.try_recv().is_err());
}

#[test]
fn launcher_queue_checks_document_before_admitting_requests() {
    let doc = document();
    let (mut handle, pending, first) = channel(&doc, launch());
    assert_eq!(pending.try_recv().unwrap().id, first);
    assert!(handle.queue(&doc, launch()).is_err());
    assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
    observe_run(&mut handle, 0);
    assert!(handle.queue(&doc, launch()).is_err());
    assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
    observe_run(&mut handle, 1);
    let mut replaced = doc.clone();
    assert!(
        replaced
            .load_xml(FIXTURE, "replacement.blue", "launcher-worker")
            .ok
    );
    assert!(handle.queue(&replaced, launch()).is_err());
    assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
    let next = handle.queue(&doc, launch()).unwrap();
    assert!(next > first);
    let queued = pending.try_recv().unwrap();
    assert_eq!(queued.id, next);
    assert_eq!(queued.observed_run, 1);
}

#[test]
fn control_edits_keep_every_kind_of_playback_running() {
    use blue_data::project::{
        ArrangementEdit, BsbEdit, BsbPresetEdit, EffectEdit, LayerEdit, LiveEdit, MixerEdit,
        MixerTap, ProjectOperation,
    };

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Kind {
        Ordinary,
        WithoutWriter,
        Clips,
        ProjectAudio,
    }
    fn submit(
        doc: &mut ProjectDocument,
        operation: ProjectOperation,
    ) -> blue_data::project::ProjectChange {
        doc.submit(operation).unwrap().unwrap()
    }

    for kind in [
        Kind::Ordinary,
        Kind::WithoutWriter,
        Kind::Clips,
        Kind::ProjectAudio,
    ] {
        let mut doc = ProjectDocument::default();
        let fixture = include_str!("../../../../../../rust/fixtures/bsb-controls.blue");
        let fixture = fixture.replacen(
            "<score",
            "<mixer><enabled>true</enabled><channel><name>Master</name>\
                 <outChannel>Master</outChannel><level>-6</level>\
                 <effectsChain bin=\"pre\"/><effectsChain bin=\"post\"/></channel>\
                 <channelList list=\"subChannels\"><channel><name>Return</name>\
                 <outChannel>Master</outChannel><level>0</level><effectsChain bin=\"pre\"/>\
                 <effectsChain bin=\"post\"><send><sendChannel>Master</sendChannel>\
                 <level>0.5</level><enabled>true</enabled></send></effectsChain>\
                 </channel></channelList></mixer><score",
            1,
        );
        assert!(doc.load_xml(&fixture, "controls.blue", "playback-kinds").ok);
        let bus = doc.mixer_snapshot().channels[0].id.clone();
        let patch = doc.mixer_patch(MixerEdit::AddEffect {
            channel: bus,
            tap: MixerTap::Pre,
            edits: vec![EffectEdit::Definition {
                name: "Half".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                comments: String::new(),
            }],
        });
        submit(&mut doc, ProjectOperation::Mixer(patch));
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(&doc).unwrap();
        let mut player = Player::default();
        let mut run = Run {
            schedule: None,
            audition: None,
            launcher: None,
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        };
        let mut performer = None;
        match kind {
            Kind::Ordinary => {
                player.live = Some(crate::engine::live::Live::new(plan.clone(), state));
                player.position = Some(0.5);
            }
            Kind::WithoutWriter => player.position = Some(0.5),
            Kind::Clips | Kind::ProjectAudio => {
                let (mut handle, _, _) = channel(&doc, LauncherCommand::Power);
                observe_run(&mut handle, 0);
                // As the worker reports once it has looked at the project.
                handle.compiling.store(false, Ordering::Release);
                if kind == Kind::ProjectAudio {
                    performer = Some(Performer::new(handle.latest.input.clone()));
                    player.live = Some(crate::engine::live::Live::new_live_input(
                        plan.clone(),
                        state,
                        crate::engine::live::Queue::default(),
                    ));
                }
                run.launcher = Some(handle);
            }
        }
        player.server = Some(run);

        let check = |player: &mut Player,
                     doc: &ProjectDocument,
                     change: &blue_data::project::ProjectChange| {
            let edit = change.inverse.live_edit().expect("a control edit");
            assert_ne!(edit, LiveEdit::Clips);
            player.reconcile(Some((doc, edit)));
            assert!(
                player.server.is_some() && !player.failed,
                "{kind:?} {edit:?}"
            );
            if let Some(handle) = player.server.as_mut().unwrap().launcher.as_mut() {
                assert_eq!(handle.latest.revision, doc.revision(), "{kind:?}");
            }
        };
        let target = doc.instrument_targets()[0].id.clone();
        let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        for index in 0..5 {
            let operation = match index {
                0 | 1 => {
                    let edit = if index == 0 {
                        BsbEdit::SetValue {
                            widget: "gain-control".into(),
                            value: 0.5,
                        }
                    } else {
                        BsbEdit::SetText {
                            widget: "note".into(),
                            value: "changed".into(),
                        }
                    };
                    let target = target.clone();
                    ProjectOperation::Arrangement(
                        doc.arrangement_patch(ArrangementEdit::Bsb { target, edit }),
                    )
                }
                2 => ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
                    target: master.clone(),
                    level: -9.,
                })),
                _ => ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
                    target: master.clone(),
                    muted: Some(index == 3),
                    solo: None,
                })),
            };
            let change = submit(&mut doc, operation);
            check(&mut player, &doc, &change);
            let undo = doc.replay(&change.inverse).unwrap();
            check(&mut player, &doc, &undo);
            let redo = doc.replay(&undo.inverse).unwrap();
            check(&mut player, &doc, &redo);
        }
        if let Some(live) = &player.live {
            assert!(live.follows(&doc), "{kind:?}");
        }
        // A stored preset has nothing to hear, so it adds no notice.
        let before = player.messages().to_string();
        if let Some(live) = &player.live {
            live.queue().take_notice();
        }
        let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
            target: target.clone(),
            edit: BsbEdit::Presets {
                edit: BsbPresetEdit::AddFolder {
                    parent: vec![],
                    name: "Stored".into(),
                },
            },
        });
        let change = submit(&mut doc, ProjectOperation::Arrangement(patch));
        check(&mut player, &doc, &change);
        match &player.live {
            Some(live) => assert_eq!(live.queue().take_notice(), None, "{kind:?}"),
            None => assert_eq!(player.messages(), before, "{kind:?}"),
        }

        // Switches follow, each on its own with its undo and redo.
        let channels = doc.mixer_snapshot().channels;
        let bus = channels.iter().find(|c| c.name == "Return").unwrap();
        let (effect, send) = (bus.pre[0].id.clone(), bus.post[0].id.clone());
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let entry = |target| MixerEdit::SetEntryEnabled {
            target,
            enabled: false,
        };
        let mixer = [
            entry(effect),
            entry(send),
            MixerEdit::SetPanningEnabled { enabled: true },
            MixerEdit::SetEnabled { enabled: false },
        ];
        for index in 0..mixer.len() + 2 {
            let operation = match index.checked_sub(mixer.len()) {
                None => ProjectOperation::Mixer(doc.mixer_patch(mixer[index].clone())),
                Some(0) => ProjectOperation::Arrangement(doc.arrangement_patch(
                    ArrangementEdit::SetEnabled {
                        target: target.clone(),
                        enabled: false,
                    },
                )),
                Some(_) => ProjectOperation::Layer(
                    doc.layer_patch(layer.clone(), LayerEdit::SetMuted { muted: true }),
                ),
            };
            let change = submit(&mut doc, operation);
            check(&mut player, &doc, &change);
            let undo = doc.replay(&change.inverse).unwrap();
            check(&mut player, &doc, &undo);
            let redo = doc.replay(&undo.inverse).unwrap();
            check(&mut player, &doc, &redo);
        }
        if let Some(live) = &player.live {
            assert!(live.follows(&doc), "{kind:?}");
        }
        // The text field is compiled, so every kind reports a notice.
        let notice = match &player.live {
            Some(live) => live.queue().take_notice().unwrap_or_default(),
            None => player.messages().to_string(),
        };
        assert!(notice.contains("next Play"), "{kind:?} {notice}");
        drop(performer);
    }
}

#[test]
fn edits_made_while_project_audio_compiled_are_heard_when_it_is_ready() {
    use blue_data::project::{MixerEdit, ProjectOperation};

    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue");
    assert!(doc.load_xml(xml, "gain.blue", "compiling").ok);
    let (handle, _, _) = channel(&doc, LauncherCommand::Power);
    let ready = handle.live_ready.clone();
    let mut player = Player::default();
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let state = plan.live_state(&doc).unwrap();
    let channels = doc.mixer_snapshot().channels;
    let mut level = |player: &mut Player, index: usize, level| {
        let target = channels[index].id.clone();
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    };
    level(&mut player, 0, -3.);
    // Nothing was deferred, so nothing says so while it compiles.
    assert!(
        !player.messages().contains("next Play"),
        "{}",
        player.messages()
    );
    *ready.lock().unwrap() = Some(LiveReady::new_live_input(plan, state, Default::default()));
    // The next poll adopts the pass; no further edit is needed.
    player.adopt_live_input();
    let notice = player.live.as_ref().unwrap().queue().take_notice();
    assert_eq!(notice, None);
    let written: Vec<_> = player
        .take_committed_values()
        .unwrap()
        .concat()
        .into_iter()
        .map(|(_, value)| value)
        .collect();
    assert_eq!(written, [-3.]);
}

/// A launcher as the UI sees it while its worker compiles.
fn starting(doc: &ProjectDocument) -> (Player, Arc<Mutex<Option<LiveReady>>>, Performer) {
    let (mut handle, _, _) = channel(doc, launch());
    observe_run(&mut handle, 0);
    let ready = handle.live_ready.clone();
    let performer = Performer::new(handle.latest.input.clone());
    let mut player = Player::default();
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    (player, ready, performer)
}

fn dry_shared_xml() -> String {
    let mixer = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .split_once("<mixer>")
        .unwrap()
        .1
        .split_once("</mixer>")
        .unwrap()
        .0;
    FIXTURE
        .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
        .replace(
            "</arrangement>",
            &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
        )
}

fn dry_shared_project() -> ProjectDocument {
    let xml = dry_shared_xml();
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "shared.blue", "shared").ok);
    doc
}

#[test]
fn score_first_requires_the_original_mixer_writers_and_startup() {
    let xml = dry_shared_xml().replace(r#"<track name="First" uniqueId="first"/>"#,
            r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
            <score>i1 0 3.9 440 0.12</score></soundObject></track>"#);
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "routed.blue", "routed").ok);
    let mut tailed = ProjectDocument::default();
    let with_tail = xml.replace("<extraRenderTime>0", "<extraRenderTime>4");
    assert!(tailed.load_xml(&with_tail, "tail.blue", "tail").ok);
    assert_eq!(tailed.mixer_snapshot().extra_render_time, 4.);
    for emit_metering in [true, false] {
        let ordinary = blue_host::compile_playback_observed(
            &doc,
            &Default::default(),
            blue_data::project::CsdOptions { emit_metering },
        )
        .0
        .unwrap();
        let (score, plan) = prepare_mixer_clips(&doc, emit_metering, &Arc::default()).unwrap();
        assert!(!score.events.is_empty());
        let (layout, _) = score_routing(&doc, &ordinary, &score, &plan).unwrap();
        assert!(layout.matches_shared_plan(&score, &plan));
        let (source, _) = layout
            .csd_text
            .split_once(";Blue Mixer Instrument")
            .unwrap();
        assert!(source.contains("ga_bluemix_0_0 +="));
        let refused = |other: &EnginePlan, candidate: &PreparedClipScore| {
            assert!(matches!(
                score_routing(&doc, other, candidate, &plan),
                Err(LauncherError::Unavailable(_))
            ));
        };
        let mut other = ordinary.clone();
        other.playback.csd_text.push_str("; changed");
        refused(&other, &score);
        let mut other = ordinary.clone();
        other.playback.parameters[0]
            .compilation_var_name
            .push_str("_changed");
        refused(&other, &score);
        let mut other = ordinary.clone();
        other
            .playback
            .mixer_gate_bindings
            .as_mut()
            .unwrap()
            .gates
            .swap(0, 1);
        refused(&other, &score);
        let mut other = ordinary.clone();
        other.render_start = 1.;
        refused(&other, &score);
        let mut other = ordinary.clone();
        other.controls[0].value = -42.;
        refused(&other, &score);
        let mut other = ordinary.clone();
        other.playback.mixer_gate_bindings.as_mut().unwrap().gates[0].initial ^= 1;
        refused(&other, &score);
        let mut other = ordinary.clone();
        other.revision += 1;
        refused(&other, &score);
        let (foreign, _) = prepare_mixer_clips(&doc, emit_metering, &Arc::default()).unwrap();
        refused(&ordinary, &foreign);

        let with_tail = blue_host::compile_playback_observed(
            &tailed,
            &Default::default(),
            blue_data::project::CsdOptions { emit_metering },
        )
        .0
        .unwrap();
        let (score, plan) = prepare_mixer_clips(&tailed, emit_metering, &Arc::default()).unwrap();
        assert!(matches!(
            score_routing(&tailed, &with_tail, &score, &plan),
            Err(LauncherError::Unavailable(_))
        ));
    }
}

#[test]
fn score_first_keeps_render_windows_on_the_ordinary_mixer() {
    let xml = dry_shared_xml().replace(r#"<track name="First" uniqueId="first"/>"#,
            r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration><timeBehavior>2</timeBehavior>
            <score>i1 0 15 440 0.12</score></soundObject></track>"#);
    for (start, end) in [(0, 4), (1, -1)] {
        let window = xml.replace("</blueData>", &format!(
                "<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>"));
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&window, "window.blue", "window").ok);
        let ordinary = doc.to_realtime_engine_plan().unwrap();
        let (score, plan) = prepare_mixer_clips(&doc, false, &Arc::default()).unwrap();
        assert_eq!(score.start_beat, f64::from(start));
        assert_eq!(score.bounded, end > 0);
        assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
        assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
        assert!(matches!(
            score_routing(&doc, &ordinary, &score, &plan),
            Err(LauncherError::Unavailable(_))
        ));
    }
}

#[test]
fn score_first_never_reuses_project_grants_to_execute_clip_scripts() {
    let xml = dry_shared_xml()
        .replacen(
            "blue.soundObject.GenericScore",
            "blue.soundObject.JavaScriptObject",
            1,
        )
        .replacen(
            "<score>i1 0 3.9 220 0.12</score>",
            "<javaScriptCode>score = '';</javaScriptCode>",
            1,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "script.blue", "script").ok);
    let error = prepare_mixer_clips(&doc, false, &Arc::default()).unwrap_err();
    assert!(error.contains("Allow scripts"), "{error}");
}

#[test]
fn launcher_handoff_orders_held_mutes_before_levels() {
    use blue_data::project::{MixerEdit, ProjectOperation};
    for routed in [true, false] {
        for after_ready in [false, true] {
            for (strip, boost) in [(0, false), (0, true), (1, true)] {
                let mut doc = dry_shared_project();
                let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
                let state = plan.live_state(&doc).unwrap();
                let route = routed.then(|| shared_routing(&doc, &score, &plan).unwrap().unwrap());
                let (mut player, ready, _performer) = starting(&doc);
                let queue = crate::engine::live::Queue::default();
                let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
                let hand_over = HandOver {
                    ready,
                    unheard: handle.unheard.clone(),
                };
                let plan = Arc::new(plan);
                let publish = || {
                    hand_over
                        .publish(plan.clone(), state, queue.clone(), route)
                        .unwrap()
                };
                // Simulate the worker publishing while the UI still
                // owns an edit, before adoption takes the second snapshot.
                let strips = doc.mixer_snapshot().channels;
                // An earlier layout edit must not ride the startup gate.
                if routed && strip == 0 && boost {
                    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
                    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                }
                let edits = [
                    MixerEdit::SetChannelGates {
                        target: strips[strip].id.clone(),
                        muted: Some(true),
                        solo: None,
                    },
                    MixerEdit::SetChannelLevel {
                        target: strips[1].id.clone(),
                        level: 0.,
                    },
                ];
                for edit in edits.into_iter().take(if boost { 2 } else { 1 }) {
                    let patch = doc.mixer_patch(edit);
                    doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                }
                if after_ready {
                    publish();
                    player.advance_live_input_revision(&doc, StartupEdit::Controls);
                } else {
                    player.advance_live_input_revision(&doc, StartupEdit::Controls);
                    publish();
                }
                player.adopt_live_input();
                let mut writes = Vec::new();
                crate::engine::live::Delivery::default()
                    .record(&plan, &queue, &mut writes)
                    .unwrap();
                assert_eq!(writes.len(), if boost { 2 } else { 1 }, "{writes:?}");
                if routed {
                    assert_eq!(writes[0], "switch barrier");
                } else {
                    assert!(
                        writes[0].starts_with("gates=") && writes[0].contains('0'),
                        "{writes:?}"
                    );
                }
                if boost {
                    assert_eq!(writes[1], "study-gain=0");
                }
            }
        }
    }
}

#[test]
fn shared_insert_refusal_retries_only_a_definitively_declined_compiler_layout() {
    let doc = dry_shared_project();
    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
    let plain = shared_routing(&doc, &score, &plan).unwrap().unwrap();
    let inserts = shared_inserts(&doc, &score, &plan).unwrap().unwrap();
    let cancelled = AtomicBool::new(false);
    for (refusal, stopped, expected) in [
        (None, false, vec![true]),
        (
            Some(EngineError::UnsupportedCapability(
                EngineError::SHARED_MIXER_COMPILE_REFUSAL,
            )),
            false,
            vec![true, false],
        ),
        (
            Some(EngineError::UnsupportedCapability(
                EngineError::SHARED_MIXER_COMPILE_REFUSAL,
            )),
            true,
            vec![true],
        ),
        (Some(EngineError::Timeout("routing")), false, vec![true]),
        (
            Some(EngineError::UnsupportedCapability("missing live routing")),
            false,
            vec![true],
        ),
    ] {
        let mut attempts = Vec::new();
        let success = refusal.is_none() || expected.len() == 2;
        let mut refusal = refusal;
        let (selected, result) =
            admit_shared_layout(&plain, Some(&inserts), &cancelled, |layout| {
                attempts.push(layout.dynamic_owners().unwrap().supports_cold_placements());
                cancelled.store(stopped, Ordering::Release);
                refusal.take().map_or(Ok(()), Err)
            });
        assert_eq!(attempts, expected);
        assert_eq!(result.is_ok(), success);
        let chosen = if expected.len() == 2 {
            &plain
        } else {
            &inserts
        };
        assert!(Arc::ptr_eq(&selected.0, &chosen.0));
        assert!(Arc::ptr_eq(&selected.1, &chosen.1));
    }
}

#[test]
fn launcher_queues_a_stereo_trim_only_on_the_confirmed_insert_layout() {
    use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectOperation};

    for cold in [true, false] {
        let mut doc = dry_shared_project();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let routing = if cold {
            shared_inserts(&doc, &score, &plan)
        } else {
            shared_routing(&doc, &score, &plan)
        }
        .unwrap()
        .unwrap();
        let (mut player, ready, _performer) = starting(&doc);
        let queue = crate::engine::live::Queue::default();
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        HandOver {
            ready,
            unheard: handle.unheard.clone(),
        }
        .publish(Arc::new(plan), state, queue.clone(), Some(routing))
        .unwrap();
        player.adopt_live_input();
        assert!(!queue.has_pending());
        let patch = doc.mixer_patch(MixerEdit::AddEffect {
            channel: doc.mixer_snapshot().channels[0].id.clone(),
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Stereo trim".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                comments: String::new(),
            }],
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert_eq!(queue.has_pending(), cold);
        assert!(player.clips_active() && !player.failed);
    }
}

#[test]
fn launcher_handoff_never_installs_a_deferred_layout_with_a_fader() {
    use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectOperation};

    for cold in [true, false] {
        for after_ready in [false, true] {
            let mut doc = dry_shared_project();
            let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            let state = plan.live_state(&doc).unwrap();
            let route = if cold {
                shared_inserts(&doc, &score, &plan)
            } else {
                shared_routing(&doc, &score, &plan)
            }
            .unwrap()
            .unwrap();
            let plan = Arc::new(plan);
            let (mut player, ready, _performer) = starting(&doc);
            let queue = crate::engine::live::Queue::default();
            let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
            let hand_over = HandOver {
                ready,
                unheard: handle.unheard.clone(),
            };
            let publish = || {
                hand_over
                    .publish(plan.clone(), state, queue.clone(), Some(route))
                    .unwrap()
            };
            let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
            let layout = if cold {
                MixerEdit::AddEffect {
                    channel: source.id.clone(),
                    tap: MixerTap::Post,
                    edits: vec![EffectEdit::Definition {
                        name: "Trim".into(),
                        inputs: 2,
                        outputs: 2,
                        modern: true,
                        code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                        comments: String::new(),
                    }],
                }
            } else {
                MixerEdit::AddSubchannel {}
            };
            let edit = |doc: &mut ProjectDocument, edit| {
                doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                    .unwrap()
                    .unwrap()
            };
            let change = edit(&mut doc, layout);
            if after_ready {
                publish();
                player.advance_live_input_revision(&doc, StartupEdit::Layout);
            } else {
                player.advance_live_input_revision(&doc, StartupEdit::Layout);
                publish();
            }
            player.adopt_live_input();
            assert!(!queue.has_pending());
            let fader = edit(
                &mut doc,
                MixerEdit::SetChannelLevel {
                    target: master.id,
                    level: 0.,
                },
            );
            player.reconcile(Some((&doc, fader.inverse.live_edit().unwrap())));
            let mut writes = Vec::new();
            crate::engine::live::Delivery::default()
                .record(&plan, &queue, &mut writes)
                .unwrap();
            assert_eq!(writes, ["study-gain=0"]);
            let mute = edit(
                &mut doc,
                MixerEdit::SetChannelGates {
                    target: source.id,
                    muted: Some(true),
                    solo: None,
                },
            );
            player.reconcile(Some((&doc, mute.inverse.live_edit().unwrap())));
            writes.clear();
            crate::engine::live::Delivery::default()
                .record(&plan, &queue, &mut writes)
                .unwrap();
            assert_eq!(writes, ["switch barrier"]);
            for action in [mute, fader] {
                let undo = doc.replay(&action.inverse).unwrap();
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            }
            crate::engine::live::Delivery::default()
                .record(&plan, &queue, &mut writes)
                .unwrap();
            let undo = doc.replay(&change.inverse).unwrap();
            player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
            assert!(player.take_single_route());
            let redo = doc.replay(&undo.inverse).unwrap();
            player.reconcile(Some((&doc, redo.inverse.live_edit().unwrap())));
            assert!(player.take_single_route() && player.clips_active() && !player.failed);
        }
    }
}

#[test]
fn launcher_hands_over_only_confirmed_shared_routes() {
    use blue_data::project::{MixerEdit, ProjectOperation};

    for admitted in [true, false] {
        let mut doc = dry_shared_project();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&doc).unwrap();
        let routing = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        assert!(routing.0.is_dynamic());
        let (mut player, ready, _performer) = starting(&doc);
        let queue = crate::engine::live::Queue::default();
        let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        let hand_over = HandOver {
            ready: ready.clone(),
            unheard: handle.unheard.clone(),
        };
        assert!(ready.lock().unwrap().is_none());
        hand_over
            .publish(
                Arc::new(plan),
                state,
                queue.clone(),
                admitted.then_some(routing),
            )
            .unwrap();
        player.adopt_live_input();
        assert_eq!(player.live.as_ref().unwrap().routed.is_some(), admitted);
        let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert_eq!(queue.has_pending(), admitted);
        assert!(player.clips_active() && !player.failed);
    }
}

#[test]
fn clip_controls_are_heard_before_and_after_the_graph_is_published() {
    use blue_data::project::{MixerEdit, ProjectOperation};

    let mut doc = ProjectDocument::default();
    let xml = FIXTURE.replace(
        "<clips ",
        "<mixer><enabled>true</enabled><channel><name>Master</name>\
             <outChannel>Master</outChannel><level>-6</level></channel></mixer><clips ",
    );
    assert!(doc.load_xml(&xml, "gain.blue", "clip-controls").ok);
    fn level(
        doc: &mut ProjectDocument,
        player: &mut Player,
        level: f64,
    ) -> blue_data::project::ProjectChange {
        let target = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
        change
    }
    let written = |player: &mut Player| -> Vec<f64> {
        player
            .take_committed_values()
            .into_iter()
            .flatten()
            .flatten()
            .map(|(_, value)| value)
            .collect()
    };
    let publish = |doc: &ProjectDocument, ready: &Mutex<Option<LiveReady>>| {
        let (_, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(doc).unwrap();
        let queue = crate::engine::live::Queue::default();
        let values: Vec<_> = plan.controls.iter().map(|c| c.value).collect();
        *ready.lock().unwrap() = Some(LiveReady::new_live_input(Arc::new(plan), state, queue));
        values
    };
    let (mut player, ready, _performer) = starting(&doc);
    // The worker compiled the revision before these edits.
    let compiled = doc.clone();
    level(&mut doc, &mut player, -3.);
    assert!(player.live.is_none() && !player.messages().contains("next Play"));
    // The worker hands over with the edit already queued, ahead of the
    // first note it goes on to ask for.
    let (_, plan) = compiled.prepare_clips(false, Default::default()).unwrap();
    let state = plan.live_state(&compiled).unwrap();
    let queue = crate::engine::live::Queue::default();
    let unheard = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
    HandOver {
        ready: ready.clone(),
        unheard: unheard.unheard.clone(),
    }
    .publish(Arc::new(plan), state, queue.clone(), None)
    .unwrap();
    assert!(queue.has_pending());
    player.adopt_live_input();
    assert_eq!(written(&mut player), [-3.]);

    let change = level(&mut doc, &mut player, -9.);
    assert_eq!(written(&mut player), [-9.]);
    let undo = doc.replay(&change.inverse).unwrap();
    player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
    assert_eq!(written(&mut player), [-3.]);
    assert!(!player.messages().contains("next Play"));
    assert!(player.clips_active() && !player.failed);

    // A second launch starts from the edited project with nothing queued.
    let (mut player, ready, _performer) = starting(&doc);
    assert!(publish(&doc, &ready).contains(&-3.));
    player.adopt_live_input();
    assert!(written(&mut player).is_empty());
}

#[test]
fn keys_follow_every_instrument_of_a_prepared_clips_graph() {
    use crate::engine::input::{
        MidiTarget,
        routing::{FocusedTarget, Mode, Routing},
    };

    let second = |id: u32, body: &str| {
        format!(
            "<instrumentAssignment arrangementId=\"{id}\" isEnabled=\"true\">\
                 <instrument type=\"blue.orchestra.GenericInstrument\">\
                 <instrumentText>{body}</instrumentText></instrument></instrumentAssignment>"
        )
    };
    let xml = FIXTURE.replace(
        "</arrangement>",
        &format!(
            "{}{}</arrangement>",
            second(2, "outs p5, p5"),
            second(3, "")
        ),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "keys.blue", "clip-keys").ok);
    let (score, _) = doc.prepare_clips(false, Default::default()).unwrap();
    let port = crate::engine::input::Port::default();
    let _performer = performer(port.clone(), &score);
    let routing = Routing::default();
    let resolve = |index: usize| {
        let target = doc.instrument_targets()[index].id.clone();
        routing.focus(FocusedTarget::Orchestra(
            doc.assignment_key(&target).unwrap(),
        ));
        routing.resolve_active(&doc, &port, 1)
    };
    assert_eq!(resolve(1), Ok(MidiTarget::Number(2)));
    // An instrument without code is not in the graph.
    assert!(resolve(2).is_err());
    routing.set_mode(Mode::Direct);
    assert_eq!(
        routing.resolve_active(&doc, &port, 2),
        Ok(MidiTarget::Number(2))
    );
    assert!(routing.resolve_active(&doc, &port, 3).is_err());
}

#[test]
fn script_clips_start_only_with_their_grant_and_stop_when_cancelled() {
    let script = |code: &str| {
        let xml = FIXTURE
            .replacen(
                "blue.soundObject.GenericScore",
                "blue.soundObject.JavaScriptObject",
                1,
            )
            .replacen(
                "<score>i1 0 3.9 220 0.12</score>",
                &format!("<javaScriptCode>{code}</javaScriptCode>"),
                1,
            );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "script.blue", "clip-script").ok);
        doc
    };
    let start = |doc: ProjectDocument, javascript| {
        let startup = Startup {
            for_play: false,
            runtime: Runtime::default(),
            document: doc,
            directory: None,
            host: blue_host::Options {
                javascript,
                ..Default::default()
            },
            ordinary: None,
            metering: false,
            log: Log::default(),
            capture_path: None,
        };
        startup.start(launch(), Arc::default()).unwrap().0
    };
    // Refused while preparing, so no engine is ever opened.
    let mut run = start(script("score = 'i1 0 1 220 0.1';"), false);
    let error = run.worker.take().unwrap().join().unwrap().unwrap_err();
    assert!(error.contains("Allow scripts"), "{error}");

    let mut run = start(script("while (true) {}"), true);
    thread::sleep(Duration::from_millis(50));
    run.cancelled.store(true, Ordering::Release);
    let worker = run.worker.take().unwrap();
    let began = std::time::Instant::now();
    worker.join().unwrap().unwrap();
    assert!(began.elapsed() < Duration::from_secs(5));
    assert!(
        run.launcher
            .take()
            .unwrap()
            .live_ready
            .lock()
            .unwrap()
            .is_none()
    );
}

#[test]
fn what_project_audio_cannot_take_is_reported_once_it_is_known() {
    use blue_data::project::{MixerEdit, ProjectOperation};

    // Whether the compile ends in a live pass, or finds none to make.
    for live_pass in [true, false] {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue");
        assert!(doc.load_xml(xml, "gain.blue", "compiling").ok);
        let (handle, _, _) = channel(&doc, LauncherCommand::Power);
        let ready = handle.live_ready.clone();
        let compiling = handle.compiling.clone();
        let mut player = Player::default();
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(&doc).unwrap();
        // Compiled into the running code, so it cannot be written.
        let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert!(
            !player.messages().contains("next Play"),
            "{}",
            player.messages()
        );
        if live_pass {
            *ready.lock().unwrap() =
                Some(LiveReady::new_live_input(plan, state, Default::default()));
            player.adopt_live_input();
            let notice = player.live.as_ref().unwrap().queue().take_notice();
            assert!(notice.is_some_and(|notice| notice.contains("next Play")));
        } else {
            compiling.store(false, Ordering::Release);
            player.adopt_live_input();
            assert!(
                player.messages().contains("next Play"),
                "{}",
                player.messages()
            );
        }
    }
}

#[test]
fn an_edit_leaves_a_preparation_to_finish() {
    let mut doc = document();
    let mut player = Player::default();
    let token = player.prepare();
    let target = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let patch =
        doc.mixer_patch(blue_data::project::MixerEdit::SetChannelLevel { target, level: -9. });
    let change = doc
        .submit(blue_data::project::ProjectOperation::Mixer(patch))
        .unwrap()
        .unwrap();
    player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
    assert!(!token.load(Ordering::Acquire) && player.preparing());
}

#[test]
fn meters_stay_matched_to_a_powered_session_across_input_edits_only() {
    use blue_data::project::{MidiInputEdit, MidiKeyMapping, MixerEdit, ProjectOperation};

    fn powered(doc: &ProjectDocument) -> (Player, Performer) {
        let (mut handle, _, _) = channel(doc, LauncherCommand::Power);
        observe_run(&mut handle, 0);
        let performer = Performer::new(handle.latest.input.clone());
        let mut player = Player::default();
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        (player, performer)
    }
    fn layout(document: &str, revision: u32) -> MeterLayout {
        let strip = crate::engine::MeterStrip {
            csd_key: "0".into(),
            strip_id: "master".into(),
        };
        MeterLayout::new(document.into(), revision, 2, vec![strip]).unwrap()
    }
    fn input_edit(doc: &mut ProjectDocument) -> blue_data::project::LiveEdit {
        let patch = doc.midi_input_patch(MidiInputEdit {
            key_mapping: Some(MidiKeyMapping::Midi),
            ..Default::default()
        });
        let change = doc
            .submit(ProjectOperation::MidiInput(patch))
            .unwrap()
            .unwrap();
        change.inverse.live_edit().unwrap()
    }

    let mut doc = document();
    let id = doc.document_id().to_owned();
    let started = doc.revision();
    let (mut player, _performer) = powered(&doc);
    assert!(player.meter_matches(&layout(&id, started), &id, started));

    let kind = input_edit(&mut doc);
    assert_eq!(kind, blue_data::project::LiveEdit::ManagedInput);
    // The session has not accepted the edit yet.
    assert!(!player.meter_matches(&layout(&id, started), &id, doc.revision()));
    player.reconcile(Some((&doc, kind)));
    let current = doc.revision();
    assert!(player.meter_matches(&layout(&id, started), &id, current));
    assert!(!player.meter_matches(&layout("other", started), "other", current));
    assert!(!player.meter_matches(&layout(&id, started + 9), &id, current));
    assert!(!player.meter_matches(&layout(&id, started), &id, current + 1));

    // An ordinary fallback keeps no claim from the launcher it replaced.
    let handle = player.server.as_mut().unwrap().launcher.as_mut().unwrap();
    handle.latest.ordinary = true;
    assert!(!player.meter_matches(&layout(&id, started), &id, current));
    player
        .server
        .as_mut()
        .unwrap()
        .launcher
        .as_mut()
        .unwrap()
        .latest
        .ordinary = false;

    // A layout edit waits for the next Play. The session stays powered and
    // keeps the meters it started with.
    let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
    let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
    let kind = change.inverse.live_edit().unwrap();
    assert_eq!(kind, blue_data::project::LiveEdit::MixerStructure);
    player.reconcile(Some((&doc, kind)));
    assert!(player.server.as_ref().unwrap().launcher.is_some());
    assert!(player.meter_matches(&layout(&id, started), &id, doc.revision()));

    let (mut player, _performer) = powered(&doc);
    let started = doc.revision();
    let patch = doc.midi_input_patch(MidiInputEdit {
        key_mapping: Some(MidiKeyMapping::TuningCps),
        ..Default::default()
    });
    let change = doc
        .submit(ProjectOperation::MidiInput(patch))
        .unwrap()
        .unwrap();
    let kind = change.inverse.live_edit().unwrap();
    player.reconcile(Some((&doc, kind)));
    assert!(player.meter_matches(&layout(&id, started), &id, doc.revision()));
    player.stop();
    assert!(!player.meter_matches(&layout(&id, started), &id, doc.revision()));
}

#[test]
fn powered_project_audio_with_a_metered_mixer_configures_only_shared_meters() {
    let xml = include_str!("../../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
        .replace(
            "<enabled>true</enabled><extraRenderTime>",
            "<enabled>true</enabled><enableMeters>true</enableMeters><extraRenderTime>",
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "mix.blue", "powered-meters").ok);
    let startup = Startup {
        for_play: false,
        host: Default::default(),
        runtime: Runtime::default(),
        metering: crate::project::metering_requested(&doc),
        document: doc,
        directory: None,
        ordinary: None,
        log: Log::default(),
        capture_path: None,
    };
    assert!(startup.metering);
    let score = startup
        .document
        .prepare_scheduled_score_with(startup.metering)
        .unwrap();
    let pass = startup
        .shared_pass(score.startup.meter_binding_map.as_ref(), 1)
        .unwrap();
    let endpoint = Endpoint {
        startup: None,
        engine: "blue-engine".into(),
        zmq: "libzmq".into(),
        csound_library: None,
        realtime_output: Default::default(),
    };
    let config = startup.session_config(&endpoint, Arc::default(), Some(&pass));
    assert_eq!(config.shared_meters.as_deref(), Some(pass.manifest()));
    assert!(config.project.unwrap().meter_manifest.is_none());
}

#[test]
fn launcher_replay_rejects_callbacks_captured_on_the_same_document_revision() {
    let doc = document();
    let (old, _, old_request) = channel(&doc, launch());
    let (mut new, pending, new_request) = channel(&doc, launch());
    observe_run(&mut new, 1);
    assert_ne!(old_request, new_request);
    assert_eq!(pending.try_recv().unwrap().id, new_request);
    let mut player = Player::default();
    let current_owner = new.latest.run;
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(new),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    assert!(
        player
            .command_clips_for(&doc, old.latest.run, launch())
            .is_err()
    );
    assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
    let current = player
        .command_clips_for(&doc, current_owner, launch())
        .unwrap();
    assert_eq!(pending.try_recv().unwrap().id, current);
    player.enable_preview_test(&doc);
    let error = player.live.as_ref().unwrap().queue().fail();
    assert_eq!(
        player.command_clips_for(&doc, current_owner, launch()),
        Err(error)
    );
    assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
}

#[test]
fn pending_score_and_clip_starts_block_audition_yield_until_rejected() {
    let doc = document();
    for command in [LauncherCommand::PlayScore, launch()] {
        let mut player = Player::default();
        let (_jobs, published) =
            player.install_test_clips_launcher(&doc, false, false, 48_000., 64, vec![1]);
        let fence = player.audition_yield_fence().unwrap();
        let id = player.command_clips_for(&doc, fence.0, command).unwrap();
        assert!(player.transport_pending());
        assert!(player.audition_yield_fence().is_none());
        assert!(player.request_audition_yield(fence).is_err());
        assert!(!player.audition_handoff_active());

        published
            .lock()
            .unwrap()
            .results
            .push(Report::failed(id, "refused".into()).result);
        player.poll_test_server();
        assert_eq!(player.audition_yield_fence(), Some(fence));
    }
}

#[test]
fn audition_yield_keeps_input_and_transport_fenced_and_stop_revokes_the_reply() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 0);
    let performer = Performer::new(handle.latest.input.clone());
    {
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.score_participating = true;
    }
    assert!(handle.latest.audition_fence().is_none());
    Arc::get_mut(handle.latest.state.as_mut().unwrap())
        .unwrap()
        .score_participating = false;
    let port = handle.latest.input.lease().unwrap();
    let press = port.press(1, 440., 0.1).unwrap();
    assert!(!performer.suspend_if_idle());
    assert!(port.ready());
    drop(press);

    let mut player = Player::default();
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let fence = player.audition_yield_fence().unwrap();
    let (token, response) = player.request_audition_yield(fence).unwrap();
    assert!(player.command_clips_for(&doc, fence.0, launch()).is_err());
    let LauncherCommand::YieldAudition { reply, .. } = pending.try_recv().unwrap().command else {
        panic!("expected the handoff before any competing transport");
    };
    player.stop();
    assert!(token.load(Ordering::Acquire));
    reply.try_send(true).unwrap();
    assert!(response.try_recv().unwrap());
    assert!(!player.finish_audition_yield(&token, true));
    assert!(!player.take_audition_restore(&token));
    assert!(!player.active());
}

#[test]
fn an_accepted_audition_yield_forgets_an_ended_score() {
    let doc = document();
    let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
    pending.try_recv().unwrap();
    observe_run(&mut handle, 0);
    let _performer = Performer::new(handle.latest.input.clone());
    let mut player = Player::default();
    // A pass that ended by itself keeps its token.
    player.score = Some(crate::engine::ScorePass {
        startup: None,
        token: Arc::default(),
        gate: None,
        edited: false,
        heard: None,
        repaired: false,
        notice: None,
    });
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let fence = player.audition_yield_fence().unwrap();
    let (token, _response) = player.request_audition_yield(fence).unwrap();
    assert!(player.finish_audition_yield(&token, true));
    assert!(player.score_token().is_none());
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn launcher_worker_publishes_adoption_then_reaps_on_cancel() {
    verify_launch(false);
    verify_launch(true);
}

fn verify_launch(powered: bool) {
    let doc = document();
    let score = doc.prepare_clip_score().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("launcher.pcm");
    let (mut handle, pending, mut first) = channel(
        &doc,
        if powered {
            LauncherCommand::Power
        } else {
            launch()
        },
    );
    let token = Arc::<AtomicBool>::default();
    let cancelled = token.clone();
    let config = Endpoint::open(&Runtime::default(), &token, true)
        .unwrap()
        .configure(token.clone(), None, None);
    let config = capture_config(config, Some(path.clone()));
    let published = handle.published.clone();
    let run = handle.latest.run;
    let worker = spawn_worker("test-clip-launcher", Arc::default(), move || {
        perform(
            (score, None, None, None, None),
            config,
            (run, false),
            &pending,
            &published,
            &cancelled,
            &Log::default(),
            None,
        )
        .map_err(LauncherError::message)
    })
    .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut waiting = powered;
    let result = loop {
        handle.refresh();
        if waiting && handle.latest.state.is_some() && handle.latest.input.ready() {
            first = handle.queue(&doc, launch()).unwrap();
            waiting = false;
        }
        if handle.latest.state.as_ref().is_some_and(|state| {
            state
                .tracks
                .iter()
                .any(|track| matches!(track.source, ClipSource::Clip(_)))
        }) && handle
            .latest
            .results
            .iter()
            .any(|result| result.request == first && result.code == ClipResultCode::Applied)
        {
            break true;
        }
        if worker.is_finished() || std::time::Instant::now() >= deadline {
            break false;
        }
        thread::sleep(Duration::from_millis(10));
    };
    thread::sleep(Duration::from_millis(100));
    token.store(true, Ordering::Release);
    worker.thread().unpark();
    worker.join().unwrap().unwrap();
    assert!(result, "{:?}", handle.latest);
    let captured = std::fs::read(path).unwrap();
    assert_eq!(&captured[..8], b"BLUEMAST");
    assert!(
        captured[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
    );
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound; paced null backend"]
fn project_audio_starts_without_the_broken_code_of_an_effect_that_is_off() {
    // A global statement refuses the Score join, so Power compiles the
    // input orchestra, whose Score startup holds the effect's code too.
    let effect = |name: &str, code: &str, on: bool| {
        format!(
            "<effectsChain bin=\"post\"><effect><name>{name}</name><enabled>{on}</enabled>\
                 <numIns>2</numIns><numOuts>2</numOuts><code>{code}</code></effect></effectsChain>"
        )
    };
    let off = effect("Off", "aout1 = nosuchopcode(ain1)\naout2 = ain2", false);
    let on = effect("On", "aout1 = otherbroken(ain1)\naout2 = ain2", true);
    for (effects, starts) in [(off.clone(), true), (off + &on, false)] {
        let chain = effects.replace("</effectsChain><effectsChain bin=\"post\">", "");
        let xml = include_str!("../../../../../../rust/fixtures/sine.blue").replace(
            "<arrangement>",
            "<globalOrcSco><globalOrc>gkHeld init 1</globalOrc></globalOrcSco><arrangement>",
        );
        let xml = xml.replace(
            "</blueData>",
            &format!(
                "<mixer><enabled>true</enabled><channel><name>Master</name>\
                     <outChannel>Master</outChannel>{chain}</channel></mixer></blueData>"
            ),
        );
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(&xml, "off.blue", "project-audio-retry");
        assert!(loaded.ok, "{loaded:?}");
        let directory = tempfile::tempdir().unwrap();
        let log = Log::default();
        let startup = Startup {
            for_play: false,
            host: Default::default(),
            runtime: Runtime::default(),
            document: doc,
            directory: Some(directory.path().into()),
            ordinary: None,
            metering: false,
            log: log.clone(),
            capture_path: Some(directory.path().join("audio.pcm")),
        };
        let (mut run, _) = startup
            .start(LauncherCommand::Power, Arc::default())
            .unwrap();
        let worker = run.worker.take().unwrap();
        let handle = run.launcher.take().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut ready = None;
        while ready.is_none() && !worker.is_finished() {
            assert!(std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
            ready = handle.live_ready.lock().unwrap().take();
        }
        let messages = log.lock().unwrap().snapshot().unwrap_or_default();
        assert!(messages.contains("Powering input only"), "{messages}");
        run.cancelled.store(true, Ordering::Release);
        worker.thread().unpark();
        let result = worker.join().unwrap();
        if starts {
            let plan = ready.expect("a live pass").plan;
            assert!(!plan.playback.csd_text.contains("nosuchopcode"));
            result.unwrap();
        } else {
            // The report names what is wrong, not the effect that is off.
            let error = result.unwrap_err();
            assert!(error.contains("otherbroken"), "{error}");
            assert!(!error.contains("nosuchopcode"), "{error}");
        }
    }
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound; paced null backend"]
fn launcher_score_refusal_reuses_the_ordinary_worker() {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(
        include_str!("../../../../../../rust/fixtures/sine.blue"),
        "score.blue",
        "score-worker-fallback",
    );
    assert!(loaded.ok, "{loaded:?}");
    let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ordinary.pcm");
    let log = Log::default();
    let request = Request {
        runtime: Runtime::default(),
        shared: None,
        mixer: None,
        sample_audio: None,
        shared_writer: false,
        queue: Default::default(),
        plan,
        directory: Some(directory.path().into()),
        looping: false,
        meters: None,
        log: log.clone(),
        capture_path: Some(path.clone()),
    };
    let startup = Startup {
        for_play: false,
        host: Default::default(),
        runtime: Runtime::default(),
        document: doc,
        directory: Some(directory.path().into()),
        ordinary: Some(request),
        metering: false,
        log: log.clone(),
        capture_path: Some(path.clone()),
    };
    let (mut run, _) = startup
        .start(LauncherCommand::PlayScore, Arc::default())
        .unwrap();
    let worker = run.worker.take().unwrap();
    worker.join().unwrap().unwrap();
    let mut handle = run.launcher.take().unwrap();
    handle.refresh();
    assert!(handle.latest.ordinary);
    assert!(handle.latest.state.is_none());
    let messages = log.lock().unwrap().snapshot().unwrap_or_default();
    assert!(
        messages.contains("Playing the prepared Score"),
        "{messages}"
    );
    let pcm = std::fs::read(path).unwrap();
    assert_eq!(&pcm[..8], b"BLUEMAST");
    assert!(
        pcm[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
    );
}

fn meter_state(transport: ScheduledTransport, run_token: u64) -> ClipSessionState {
    ClipSessionState {
        frame: 0,
        run_token,
        beat: 0.,
        pass: 0,
        applied_revision: 1,
        applied_wire_revision: 2,
        limits: blue_host::engine::ClipLimits::default(),
        retained_clips: vec![],
        commands_in_flight: false,
        sample_rate: 48_000.,
        ksmps: 64,
        transport,
        score_participating: transport == ScheduledTransport::Playing,
        audition_active: false,
        loop_range: None,
        tracks: vec![],
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }
}

#[test]
fn shared_return_peaks_follow_only_the_confirmed_incarnation_and_stint() {
    use blue_host::engine::{DynamicMeterBinding, DynamicMeters, MeterWindow};
    let layout = MeterLayout::new(
        "doc".into(),
        1,
        2,
        vec![crate::engine::MeterStrip {
            csd_key: "sub_Master".into(),
            strip_id: "master".into(),
        }],
    )
    .unwrap();
    let mut pass = Pass::new(MeterPass::new(layout, 7), Arc::default());
    let log = Log::default();
    let mut state = meter_state(ScheduledTransport::Parked, 1);
    let measured = |sequence, peak| MeterWindow {
        sequence,
        lanes: vec![[peak; 3], [peak / 2.; 3]],
    };
    let room = |incarnation, window| DynamicMeters {
        bindings: Arc::from([DynamicMeterBinding {
            owner: "room".into(),
            token: 2,
            incarnation,
        }]),
        window,
        unavailable: false,
    };
    state.meters = Some(measured(1, 0.5));
    pass.deliver(&state, Some(&room(7, Some(measured(1, 0.9)))), true, &log);
    let crate::engine::MeterObservation::Data(first) = pass.current.consume() else {
        panic!("missing shared window")
    };
    assert_eq!(first.lanes.len(), 4);
    assert_eq!(first.lanes[3].max_peak, 0.45);
    assert_eq!(
        pass.current.clear_peaks(first.pass, "room", "route_2_7"),
        Some(1)
    );
    state.meters = None;
    let empty = DynamicMeters {
        bindings: Arc::default(),
        window: None,
        unavailable: false,
    };
    pass.deliver(&state, Some(&empty), true, &log);
    pass.deliver(&state, Some(&room(8, None)), true, &log);
    assert!(pass.current.return_key("room").is_none());
    state.meters = Some(measured(2, 0.4));
    pass.deliver(&state, Some(&room(8, Some(measured(2, 0.12)))), true, &log);
    assert!(
        pass.current
            .clear_peaks(first.pass, "room", "route_2_7")
            .is_none()
    );
    let crate::engine::MeterObservation::Data(next) = pass.current.consume() else {
        panic!("missing restored window")
    };
    assert_eq!(next.lanes[2].max_peak, 0.12);
    assert_eq!(next.lanes[0].peak, 0.4);
    state.run_token += 1;
    pass.deliver(&state, Some(&room(8, Some(measured(3, 0.9)))), true, &log);
    assert!(pass.current.return_key("room").is_none());
    assert!(
        pass.current
            .clear_peaks(first.pass, "room", "route_2_8")
            .is_none()
    );
}

#[test]
fn pass_rotates_on_replay_and_clears_to_idle_on_park_completion_and_drop() {
    let layout = MeterLayout::new(
        "doc".into(),
        1,
        2,
        vec![crate::engine::MeterStrip {
            csd_key: "0".into(),
            strip_id: "master".into(),
        }],
    )
    .unwrap();
    let observation = Arc::new(Mutex::new(Observation::default()));
    let mut pass = Pass::new(MeterPass::new(layout, 7), observation.clone());
    let state = meter_state;
    let window = |seq| blue_host::engine::MeterWindow {
        sequence: seq,
        lanes: vec![[0.2, 0.4, 0.4], [0.2, 0.4, 0.4]],
    };

    // First active stint binds pass 1 and publishes readings.
    let first = pass
        .observe(&state(ScheduledTransport::Playing, 1), false)
        .unwrap();
    first.publish(&window(1)).unwrap();
    let first_id = match first.consume() {
        crate::engine::MeterObservation::Data(frame) => frame.pass,
        other => panic!("expected data frame, got {other:?}"),
    };
    assert_eq!(first_id.pass, 1);

    // Stop/Park on an unpowered silent session invalidates and clears to Idle.
    assert!(
        pass.observe(&state(ScheduledTransport::Parked, 1), false)
            .is_none()
    );
    assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));
    assert!(matches!(
        first.consume(),
        crate::engine::MeterObservation::Unavailable { .. }
    ));

    // Replay rotates to pass 2 so no reading from pass 1 can reappear.
    let second = pass
        .observe(&state(ScheduledTransport::Playing, 2), false)
        .unwrap();
    let second_id = match second.consume() {
        crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
        other => panic!("expected unavailable new pass, got {other:?}"),
    };
    assert_eq!(second_id.pass, 2);

    // Completion also retires to Idle.
    assert!(
        pass.observe(&state(ScheduledTransport::Completed, 2), false)
            .is_none()
    );
    assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));

    // Powered live-input session stays Active across Parked and rotates on new run_token.
    let powered = pass
        .observe(&state(ScheduledTransport::Parked, 3), true)
        .unwrap();
    let powered_id = match powered.consume() {
        crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
        other => panic!("expected unavailable powered pass, got {other:?}"),
    };
    assert_eq!(powered_id.pass, 3);
    powered.publish(&window(2)).unwrap();
    let replayed = pass
        .observe(&state(ScheduledTransport::Playing, 4), true)
        .unwrap();
    let replayed_id = match replayed.consume() {
        crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
        other => panic!("expected rotated pass on replay, got {other:?}"),
    };
    assert_eq!(replayed_id.pass, 4);

    // Live-only input observation publishes and invalidates defects.
    let mut live_state = EngineState {
        lifecycle: blue_host::engine::Lifecycle::Running,
        stop_reason: blue_host::engine::StopReason::None,
        engine_created: true,
        running: true,
        sample_frames: 64,
        sample_rate: 48_000.,
        ksmps: 64,
        sequence: 1,
        last_error: String::new(),
        pass_id: Some(1),
        csound_errors: None,
        meters: Some(window(3)),
        meters_unavailable: false,
        dynamic_meters: None,
        output: Vec::new(),
    };
    pass.observe_input(&mut live_state, &Log::default());
    assert!(matches!(
        replayed.consume(),
        crate::engine::MeterObservation::Data(frame) if frame.sequence == 3
    ));
    live_state.meters_unavailable = true;
    pass.observe_input(&mut live_state, &Log::default());
    assert!(matches!(
        replayed.consume(),
        crate::engine::MeterObservation::Unavailable { .. }
    ));

    // The observation that starts a new pass may carry readings of the old
    // one, so the new pass shows none of them and accepts the next window.
    let mut rotating = state(ScheduledTransport::Playing, 5);
    rotating.meters = Some(window(4));
    rotating.meters_unavailable = true;
    let log = Log::default();
    pass.deliver(&rotating, None, true, &log);
    let Metering::Active(fifth) = observation.lock().unwrap().meters.clone() else {
        panic!("expected an active pass");
    };
    match fifth.consume() {
        crate::engine::MeterObservation::Unavailable { pass, .. } => assert_eq!(pass.pass, 5),
        other => panic!("readings crossed into the new pass: {other:?}"),
    }
    assert!(
        !log.lock()
            .unwrap()
            .snapshot()
            .unwrap_or_default()
            .contains("unavailable")
    );
    let mut next = state(ScheduledTransport::Playing, 5);
    next.meters = Some(window(5));
    pass.deliver(&next, None, true, &log);
    assert_eq!(next.meters.as_ref().unwrap().sequence, 5);
    assert!(matches!(
        fifth.consume(),
        crate::engine::MeterObservation::Data(frame) if frame.sequence == 5
    ));

    // Teardown (Drop) invalidates and clears observation to Idle.
    drop(pass);
    assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));
    assert!(matches!(
        replayed.consume(),
        crate::engine::MeterObservation::Unavailable { .. }
    ));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn mixed_worker_refresh_waits_for_the_queued_scene_and_processes_stop() {
    check_mixed_worker_refresh(false);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn mixed_worker_dispatches_cancel_and_scoped_stop_while_refresh_is_blocked() {
    check_mixed_worker_refresh(true);
}

fn check_mixed_worker_refresh(interrupt: bool) {
    use blue_data::project::{ClipsEdit, ClipsSlot, ProjectOperation};
    let mut doc = ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/mixed-scene.blue"),
            "mixed.blue",
            "mixed-worker"
        )
        .ok
    );
    let dir = tempfile::tempdir().unwrap();
    for name in ["take.wav", "echo.wav"] {
        crate::test_support::write_track_wave(&dir.path().join(name), 2048, -2048);
    }
    let options = blue_host::Options {
        audio_root: Some(dir.path().canonicalize().unwrap()),
        ..Default::default()
    };
    let (score, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
    assert!(media.is_some());
    let scene = |grid| LauncherCommand::Scene {
        changes: ["take", "pulse", "echo"]
            .into_iter()
            .map(|id| LauncherChange::Play {
                clip_id: id.into(),
                entry: ClipEntry::FromStart,
            })
            .collect(),
        grid,
    };
    let (mut handle, pending, first) = channel(&doc, scene(ClipGrid::Immediate));
    let cancelled = Arc::new(AtomicBool::new(false));
    let token = cancelled.clone();
    let refresh = ClipRefreshChannel::new(cancelled.clone());
    handle.refresher = Some(ClipRefresher::spawn(refresh.clone()).unwrap());
    let config = Endpoint::open(&Runtime::default(), &token, true)
        .unwrap()
        .configure(token.clone(), None, None);
    let config = capture_config(config, Some(dir.path().join("mixed.pcm")));
    let published = handle.published.clone();
    let run = handle.latest.run;
    let requested = refresh.clone();
    let worker = spawn_worker("mixed-refresh", Arc::default(), move || {
        perform(
            (score, None, None, None, media),
            config,
            (run, false),
            &pending,
            &published,
            &cancelled,
            &Log::default(),
            Some(refresh),
        )
        .map_err(LauncherError::message)
    })
    .unwrap();
    let wait = |handle: &mut Handle, ready: &dyn Fn(&LauncherStatus) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            handle.refresh();
            if ready(&handle.latest) {
                break;
            }
            assert!(
                !worker.is_finished() && Instant::now() < deadline,
                "{:?}",
                handle.latest
            );
            thread::sleep(Duration::from_millis(5));
        }
    };
    let applied = |s: &LauncherStatus, id| {
        s.results
            .iter()
            .any(|entry| entry.request == id && entry.code == ClipResultCode::Applied)
    };
    wait(&mut handle, &|s| applied(s, first));
    let before = handle.latest.state.as_ref().unwrap().applied_wire_revision;
    let grid = if interrupt {
        ClipGrid::Bar
    } else {
        ClipGrid::Beat
    };
    let queued = handle.queue(&doc, scene(grid)).unwrap();
    wait(&mut handle, &|s| {
        s.state
            .as_ref()
            .is_some_and(|state| state.tracks.iter().any(|track| track.pending.is_some()))
    });
    handle.compiling.store(false, Ordering::Release);
    let mut player = Player::default();
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: token.clone(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let change = doc
        .submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "hit".into(),
                    group_id: "launcher".into(),
                    track_id: "keys".into(),
                },
                clip_id: "pulse".into(),
                text: "i1 0 0.375 1500 0.125".into(),
            },
        )))
        .unwrap()
        .unwrap();
    assert!(
        player
            .reconcile(Some((&doc, change.inverse.live_edit().unwrap())))
            .is_none()
    );
    let handle = player.server.as_mut().unwrap().launcher.as_mut().unwrap();
    if interrupt {
        let frame = handle.latest.state.as_ref().unwrap().frame;
        let echo = handle
            .latest
            .bindings
            .iter()
            .find(|b| b.clip_id == "echo")
            .unwrap()
            .track_key;
        let blocked = |s: &LauncherStatus, count| {
            let state = s.state.as_ref().unwrap();
            !state.commands_in_flight
                && state.frame > frame
                && state.tracks.iter().filter(|t| t.pending.is_some()).count() == count
                && !can_refresh_clips(state)
                && state.applied_wire_revision == before
                && s.clip_refresh_revision < doc.revision()
                && requested.current(doc.revision())
                && !requested.has_waiting()
        };
        // The refresh worker has taken the edit. The audio thread has
        // consumed the scene, but all three Tracks await the next bar.
        wait(handle, &|s| blocked(s, 3));
        let cancel = handle
            .queue(&doc, LauncherCommand::CancelTrack(queued, echo))
            .unwrap();
        wait(handle, &|s| {
            blocked(s, 2)
                && s.results.iter().any(|r| {
                    r.request == cancel
                        && r.native_id.is_some()
                        && r.code == ClipResultCode::Cancelled
                })
                && s.state.as_ref().unwrap().tracks.iter().any(|t| {
                    t.track_key == echo
                        && t.pending.is_none()
                        && matches!(t.source, ClipSource::Clip(_))
                })
        });
        // Stop the still-sounding recording without cancelling the two
        // surviving reservations or consuming the deferred edit.
        let stop = handle
            .queue(&doc, LauncherCommand::StopClip("echo".into()))
            .unwrap();
        wait(handle, &|s| {
            blocked(s, 2)
                && applied(s, stop)
                && s.state.as_ref().unwrap().tracks.iter().any(|t| {
                    t.track_key == echo && t.pending.is_none() && t.source == ClipSource::Stopped
                })
        });
    }
    wait(handle, &|s| {
        let state = s.state.as_ref().unwrap();
        if state.tracks.iter().any(|track| track.pending.is_some()) {
            assert_eq!(state.applied_wire_revision, before);
            assert!(s.clip_refresh_revision < doc.revision());
        }
        applied(s, queued)
            && state.applied_wire_revision > before
            && s.clip_refresh_revision == doc.revision()
    });
    assert!(
        !handle.latest.clips_waiting,
        "{:?}",
        handle.latest.clip_notice
    );
    let stop = handle
        .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
        .unwrap();
    wait(handle, &|s| applied(s, stop));
    token.store(true, Ordering::Release);
    worker.thread().unpark();
    worker.join().unwrap().unwrap();
}

#[test]
fn mixed_loop_refresh_ignores_stale_work_and_never_unlocks_a_fresh_launch() {
    use blue_data::project::{
        BlueLiveEdit, BlueLiveSlot, ClipsEdit, ClipsSlot, HostReply, LiveEdit, ProjectOperation,
    };
    let xml =
        include_str!("../../../../../../rust/crates/blue-host/tests/fixtures/mixed-scene.blue");
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "mixed.blue", "mixed-refresh").ok);
    assert!(doc.has_sound_object_loops());
    let (initial, _) = doc
        .prepare_audio_bin(false, &mut |_| {
            Ok(HostReply::Audio {
                path: "/audio.wav".into(),
                channels: 2,
                sample_rate: 48000,
                frames: 48000,
            })
        })
        .unwrap();
    let play = || LauncherCommand::Scene {
        changes: vec![LauncherChange::Play {
            clip_id: "pulse".into(),
            entry: ClipEntry::FromStart,
        }],
        grid: ClipGrid::Immediate,
    };
    let (mut handle, pending, _) = channel(&doc, play());
    pending.try_recv().unwrap();
    observe_run(&mut handle, 1);
    let owner = handle.latest.run;
    handle.compiling.store(false, Ordering::Release);
    let cancelled = Arc::new(AtomicBool::new(false));
    let refresh = ClipRefreshChannel::new(cancelled.clone());
    refresh.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    handle.refresher = Some(ClipRefresher::spawn(refresh.clone()).unwrap());
    let mut player = Player::default();
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled,
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });
    let prepare = |player: &mut Player, doc: &ProjectDocument, kind: LiveEdit| {
        assert!(player.reconcile(Some((doc, kind))).is_none());
        assert!(!player.drop_held_live_edits());
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(item) = refresh.take_prepared() {
                assert_eq!(item.document_revision, doc.revision());
                break item;
            }
            assert!(Instant::now() < deadline, "mixed refresh never prepared");
            thread::yield_now();
        }
    };
    let edit = doc
        .submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "hit".into(),
                    group_id: "launcher".into(),
                    track_id: "keys".into(),
                },
                clip_id: "pulse".into(),
                text: "i1 0 0.375 1500 0.125".into(),
            },
        )))
        .unwrap()
        .unwrap();
    let changed = prepare(&mut player, &doc, edit.inverse.live_edit().unwrap());
    assert_eq!(changed.batch.updates[0].events[0].pfields[3], 1500.);
    let mut graph = ClipGraphState::from_initial(&initial);
    let state = player.clips_status().unwrap().state.as_deref().unwrap();
    let candidate = graph.plan_batch(&changed.batch, state).candidate.unwrap();
    assert_eq!(candidate.score.clips.len(), initial.clips.len());
    for (before, after) in initial.clips.iter().zip(&candidate.score.clips) {
        if before.clip_id == "pulse" {
            assert_eq!(before.instance_id, after.instance_id);
            assert_eq!(after.events[0].pfields[3], 1500.);
        } else {
            assert_eq!(before, after);
        }
    }
    assert!(player.command_clips_for(&doc, owner, play()).is_err());
    let undo = doc.replay(&edit.inverse).unwrap();
    let restored = prepare(&mut player, &doc, undo.inverse.live_edit().unwrap());
    assert_eq!(restored.batch.updates[0].events[0].pfields[3], 750.);
    assert!(matches!(
        refresh
            .try_publish(&changed, || panic!("stale edit"))
            .unwrap(),
        refresh::Publication::Superseded
    ));
    // Adding and undoing a Live cell are both ManagedInput operations.
    // Neither may leave an older successful or refused snapshot current.
    let live = doc
        .submit(ProjectOperation::BlueLive(doc.blue_live_patch(
            BlueLiveEdit::Create {
                slot: BlueLiveSlot { column: 0, row: 0 },
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(live.inverse.live_edit(), Some(LiveEdit::ManagedInput));
    assert!(
        prepare(&mut player, &doc, live.inverse.live_edit().unwrap())
            .failure
            .is_some()
    );
    assert!(matches!(
        refresh
            .try_publish(&restored, || panic!("pre-Live snapshot"))
            .unwrap(),
        refresh::Publication::Superseded
    ));
    let note = doc
        .submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "hit".into(),
                    group_id: "launcher".into(),
                    track_id: "keys".into(),
                },
                clip_id: "pulse".into(),
                text: "i1 0 0.375 1500 0.125".into(),
            },
        )))
        .unwrap()
        .unwrap();
    assert!(
        prepare(&mut player, &doc, note.inverse.live_edit().unwrap())
            .failure
            .is_some()
    );
    let undo_note = doc.replay(&note.inverse).unwrap();
    let refused = prepare(&mut player, &doc, undo_note.inverse.live_edit().unwrap());
    graph.record_publish_failure(
        refused.failure.unwrap(),
        refused.batch,
        refused.document_revision,
    );
    assert!(graph.waiting());
    assert!(graph.clip_notice().is_some());
    let undo_live = doc.replay(&live.inverse).unwrap();
    assert_eq!(undo_live.inverse.live_edit(), Some(LiveEdit::ManagedInput));
    let restored = prepare(&mut player, &doc, undo_live.inverse.live_edit().unwrap());
    assert!(restored.failure.is_none());
    assert_eq!(restored.batch.updates[0].events[0].pfields[3], 750.);
    assert!(!refresh.current(refused.document_revision));
    let plan = graph.plan_batch(
        &restored.batch,
        player.clips_status().unwrap().state.as_deref().unwrap(),
    );
    assert!(plan.candidate.is_none() && plan.over_limit.is_none());
    graph.set_refusals(plan.refusals, restored.document_revision);
    assert!(!graph.waiting());
    assert!(graph.clip_notice().is_none());
    player
        .command_clips_for(&doc, owner, LauncherCommand::StopAll(ClipGrid::Immediate))
        .unwrap();
    assert!(matches!(
        pending.try_recv().unwrap().command,
        LauncherCommand::StopAll(_)
    ));
    drop(player);
    assert!(matches!(
        refresh
            .try_publish(&restored, || panic!("retired session"))
            .unwrap(),
        refresh::Publication::Superseded
    ));
}

#[test]
fn clip_edit_emits_no_next_play_notice_while_unrelated_waiting_edit_stays_marked() {
    use blue_data::project::{ClipsEdit, ClipsSlot, LiveEdit, ProjectOperation};

    let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks><track name="One" uniqueId="t1"/></tracks>
    </trackLayerGroup>
  </score>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>LoopOne</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>
</blueData>"##;
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(xml, "clips.blue", "notice-test").ok);
    let (initial, _) = doc
        .prepare_clips(false, blue_data::project::ClipHost::default())
        .unwrap();
    let (mut handle, _, _) = channel(&doc, LauncherCommand::Power);
    observe_run(&mut handle, 1);
    handle.compiling.store(false, Ordering::Release);
    let cancelled = Arc::new(AtomicBool::new(false));
    let refresh_channel = ClipRefreshChannel::new(cancelled);
    refresh_channel.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
    handle.refresher = Some(ClipRefresher::spawn(refresh_channel.clone()).unwrap());

    let mut player = Player::default();
    player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
    player.server = Some(Run {
        schedule: None,
        audition: None,
        launcher: Some(handle),
        pause: None,
        cancelled: Arc::default(),
        current: Arc::default(),
        worker: None,
        latest: Observation::default(),
    });

    // Pure clip edit: NO next-Play notice, NOT out of date, queued on refresher.
    let slot = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t1".into(),
    };
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot: slot.clone(),
            clip_id: "c1".into(),
            text: "i1 0 1 880".into(),
        },
    )))
    .unwrap()
    .unwrap();
    assert!(player.reconcile(Some((&doc, LiveEdit::Clips))).is_none());
    assert!(!player.out_of_date(None));
    assert!(!player.test_log().contains("heard on the next Play"));

    let deadline = Instant::now() + Duration::from_secs(5);
    let prepared = loop {
        if let Some(item) = refresh_channel.take_prepared() {
            break item;
        }
        assert!(Instant::now() < deadline, "refresher timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(prepared.batch.updates[0].events[0].pfields[3], 880.);

    // Unrelated instrument body edit waits for next Play, does NOT block
    // subsequent clip note updates!
    let inst1 = doc.instrument_targets()[0].id.clone();
    let patch = doc.patch(
        None,
        blue_data::project::ProjectEdit {
            title: None,
            score_text: None,
            instrument: Some(blue_data::project::InstrumentEdit {
                target: inst1,
                text: "out oscil 0.3, p4".into(),
                comment: None,
                global_orc: None,
                global_sco: None,
                always_on: None,
            }),
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    assert!(player.reconcile(Some((&doc, LiveEdit::Compiled))).is_some());
    assert!(player.out_of_date(None));
    assert!(player.test_log().contains("heard on the next Play"));

    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot,
            clip_id: "c1".into(),
            text: "i1 0 1 660".into(),
        },
    )))
    .unwrap()
    .unwrap();
    assert!(player.reconcile(Some((&doc, LiveEdit::Clips))).is_none());
    assert!(player.out_of_date(None));
    let expected_rev = doc.revision();
    let deadline = Instant::now() + Duration::from_secs(5);
    let prepared = loop {
        if let Some(item) = refresh_channel.take_prepared()
            && item.document_revision >= expected_rev
        {
            break item;
        }
        assert!(Instant::now() < deadline, "refresher timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(prepared.batch.updates[0].events[0].pfields[3], 660.);

    // ClearCell classifies as LiveEdit::Stored and STILL triggers a refresh
    // so removed clips leave bindings and clear notices.
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::ClearCell {
            slot: ClipsSlot {
                scene_id: "s1".into(),
                group_id: "group".into(),
                track_id: "t1".into(),
            },
            expected: blue_data::project::ClipsExpected::Clip {
                clip_id: "c1".into(),
            },
        },
    )))
    .unwrap()
    .unwrap();
    let clear_rev = doc.revision();
    player.reconcile(Some((&doc, LiveEdit::Stored)));
    let deadline = Instant::now() + Duration::from_secs(5);
    let cleared = loop {
        if let Some(item) = refresh_channel.take_prepared()
            && item.document_revision >= clear_rev
        {
            break item;
        }
        assert!(Instant::now() < deadline, "clear refresher timed out");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(!cleared.batch.present_clip_ids.contains("c1"));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn looping_clip_switches_pitch_at_repeat_while_other_track_and_one_shot_continue() {
    check_refresh_at_repeat(LoopSource::Generic);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn literal_machine_refresh_at_repeat_keeps_other_track_and_one_shot() {
    check_refresh_at_repeat(LoopSource::Machine);
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
fn piano_roll_refresh_at_repeat_keeps_other_track_and_one_shot() {
    check_refresh_at_repeat(LoopSource::PianoRoll);
}

enum LoopSource {
    Generic,
    Machine,
    PianoRoll,
}

fn check_refresh_at_repeat(source: LoopSource) {
    let machine = matches!(source, LoopSource::Machine);
    use blue_data::project::{ClipsEdit, ClipsSlot, ProjectOperation};

    let edited = |name: &str, duration: &str, notes: &str| {
        let (kind, body) = if machine {
            (
                "Machine",
                format!(
                    r#"<timeBehavior>2</timeBehavior><outputMode>SCORE</outputMode>
                    <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
                    <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText>{notes}</noteText><commandLine/></scoreGeneration><comment/>"#
                ),
            )
        } else {
            ("GenericScore", format!("<scoreText>{notes}</scoreText>"))
        };
        format!(
            r#"<soundObject type="blue.soundObject.{kind}">
                <subjectiveDuration>{duration}</subjectiveDuration><startTime>0</startTime>
                <name>{name}</name>{body}</soundObject>"#
        )
    };
    let looping = if matches!(source, LoopSource::PianoRoll) {
        r#"<soundObject type="blue.soundObject.PianoRoll">
                <name>Loop</name><subjectiveDuration>1</subjectiveDuration><timeBehavior>2</timeBehavior>
                <instrumentId>1</instrumentId>
                <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt;</noteTemplate>
                <pianoNote><start>0</start><duration>1</duration><octave>8</octave><scaleDegree>9</scaleDegree></pianoNote>
            </soundObject>"#.to_owned()
    } else {
        edited("Loop", "1", "i1 0 1 440")
    };
    let hit = edited("OneShot", "1.5", "i3 0 1.5 554");
    // A pitch-dependent offset distinguishes even the first sample of
    // the repeat, where both sines start at zero. Short onset markers on
    // the continuing voices expose otherwise phase-aligned restarts.
    let xml = format!(
        r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps><channels>1</channels></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>LoopInst</name><instrumentText>a1 poscil 0.25, p4
out a1 + p4 * 0.0001</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="2" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>KeepInst</name><instrumentText>a1 poscil 0.15, p4
aAttack linseg 0.03, 0.02, 0
out a1 + aAttack</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="3" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>OneShotInst</name><instrumentText>a1 poscil 0.20, p4
aAttack linseg 0.03, 0.02, 0
out a1 + aAttack</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="One" uniqueId="t1"/>
        <track name="Two" uniqueId="t2"/>
        <track name="Three" uniqueId="t3"/>
      </tracks>
    </trackLayerGroup>
  </score>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        {looping}
      </clip>
      <clip id="c2" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>Keep</name><scoreText>i2 0 2 330</scoreText>
        </soundObject>
      </clip>
      <clip id="c3" groupId="group" trackId="t3" mode="oneShot">
        {hit}
      </clip>
    </scene>
  </clips>
</blueData>"##
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "live-refresh.blue", "engine-test").ok);
    let (score, _) = doc
        .prepare_clips(false, blue_data::project::ClipHost::default())
        .unwrap();
    let output = tempfile::tempdir().unwrap();
    let path = output.path().join("refresh.raw");
    let (mut handle, pending, _) = channel(
        &doc,
        LauncherCommand::Scene {
            changes: vec![
                LauncherChange::Play {
                    clip_id: "c1".into(),
                    entry: ClipEntry::FromStart,
                },
                LauncherChange::Play {
                    clip_id: "c2".into(),
                    entry: ClipEntry::FromStart,
                },
                LauncherChange::Play {
                    clip_id: "c3".into(),
                    entry: ClipEntry::FromStart,
                },
            ],
            grid: ClipGrid::Immediate,
        },
    );
    let cancelled = Arc::new(AtomicBool::new(false));
    let token = cancelled.clone();
    let refresh_channel = ClipRefreshChannel::new(cancelled.clone());
    let refresher = ClipRefresher::spawn(refresh_channel.clone()).unwrap();
    handle.refresher = Some(refresher);
    let config = Endpoint::open(&Runtime::default(), &token, true)
        .unwrap()
        .configure(token.clone(), None, None);
    let config = capture_config(config, Some(path.clone()));
    let published = handle.published.clone();
    let run = handle.latest.run;
    let log = Log::default();
    let worker_log = log.clone();
    let worker = spawn_worker("test-clip-refresh", Arc::default(), move || {
        perform(
            (score, None, None, None, None),
            config,
            (run, false),
            &pending,
            &published,
            &cancelled,
            &worker_log,
            Some(refresh_channel),
        )
        .map_err(LauncherError::message)
    })
    .unwrap();

    // Wait until all three clips are sounding.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        handle.refresh();
        if handle.latest.state.as_ref().is_some_and(|s| {
            s.tracks
                .iter()
                .filter(|t| matches!(t.source, ClipSource::Clip(_)))
                .count()
                == 3
        }) {
            break;
        }
        if worker.is_finished() {
            let result = worker.join();
            let messages = log.lock().unwrap().snapshot().unwrap_or_default();
            panic!("worker exited early: {result:?}\nlog:\n{messages}");
        }
        assert!(
            Instant::now() < deadline,
            "{:?}\nlog:\n{}",
            handle.latest,
            log.lock().unwrap().snapshot().unwrap_or_default()
        );
        thread::sleep(Duration::from_millis(10));
    }

    let scene = handle.latest.activations.clone();
    let initial_wire = handle.latest.state.as_ref().unwrap().applied_wire_revision;

    // Edit loop c1 from 440 -> 880 Hz and one-shot c3 from 554 -> 660 Hz mid-cycle.
    thread::sleep(Duration::from_millis(120));
    let slot = ClipsSlot {
        scene_id: "s1".into(),
        group_id: "group".into(),
        track_id: "t1".into(),
    };
    let edit = if matches!(source, LoopSource::PianoRoll) {
        ProjectOperation::ClipsPianoRoll(doc.clips_piano_roll_patch(
            slot,
            "c1".into(),
            blue_data::project::PianoRollEdit::MoveNote {
                index: 0,
                start: 0.,
                octave: 9,
                scale_degree: 9,
            },
        ))
    } else {
        ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
            slot,
            clip_id: "c1".into(),
            text: "i1 0 1 880".into(),
        }))
    };
    doc.submit(edit).unwrap().unwrap();
    doc.submit(ProjectOperation::Clips(doc.clips_patch(
        ClipsEdit::SetClipText {
            slot: ClipsSlot {
                scene_id: "s1".into(),
                group_id: "group".into(),
                track_id: "t3".into(),
            },
            clip_id: "c3".into(),
            text: "i3 0 1.5 660".into(),
        },
    )))
    .unwrap()
    .unwrap();
    handle.refresher.as_ref().unwrap().enqueue(&doc);

    let edit_rev = doc.revision();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        handle.refresh();
        // The graph commit can precede the first native observation
        // carrying its wire revision.
        if handle.latest.clip_refresh_revision >= edit_rev
            && (handle.latest.clips_waiting
                || handle
                    .latest
                    .state
                    .as_ref()
                    .is_some_and(|state| state.applied_wire_revision > initial_wire))
        {
            break;
        }
        if worker.is_finished() {
            let result = worker.join();
            let messages = log.lock().unwrap().snapshot().unwrap_or_default();
            panic!("worker exited early during refresh: {result:?}\nlog:\n{messages}");
        }
        assert!(
            Instant::now() < deadline,
            "{:?}\nlog:\n{}",
            handle.latest,
            log.lock().unwrap().snapshot().unwrap_or_default()
        );
        thread::sleep(Duration::from_millis(10));
    }
    // This is the last status observation, at refresh confirmation.
    // The PCM below independently checks continuity through the repeat.
    let confirmation = &handle.latest;
    thread::sleep(Duration::from_millis(1200));
    token.store(true, Ordering::Release);
    worker.thread().unpark();
    worker.join().unwrap().unwrap();

    let captured = std::fs::read(path).unwrap();
    assert_eq!(&captured[..8], b"BLUEMAST");
    let samples: Vec<f64> = captured[16..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|chunk| f64::from_le_bytes(*chunk))
        .collect();
    assert_eq!(
        u32::from_le_bytes(captured[8..12].try_into().unwrap()),
        48_000
    );
    assert_eq!(u32::from_le_bytes(captured[12..16].try_into().unwrap()), 1);
    assert_eq!(scene.len(), 3);
    let origin = scene.values().next().unwrap().0;
    assert!(scene.values().all(|&(frame, _)| frame == origin));
    assert!(
        !confirmation.clips_waiting,
        "{:?}",
        confirmation.clip_notice
    );
    assert_eq!(confirmation.activations, scene);
    let t0 = usize::try_from(origin).unwrap();
    // 120 bpm, one beat. The edited loop alone restarts at this boundary.
    let repeat = t0 + 24_000;
    eprintln!("Scene frame {t0}, first repeat frame {repeat}");
    assert!(
        samples.len() >= t0 + 46_000,
        "too few samples: len={}, t0={t0}",
        samples.len()
    );
    // All three sines start at zero. Require the pitch offset and both
    // attack markers to be audible before relying on them at the repeat.
    let onset = 440. * 0.0001 + 0.03 + 0.03;
    assert!(
        (samples[t0] - onset).abs() < 0.0001,
        "scene onset {t0}: {} vs {onset}",
        samples[t0]
    );
    // Exclude the attack markers and the approach to the one-shot
    // release. Neither phase nor the boundary is fitted to the capture.
    for (frame, &sample) in samples[..t0 + 34_000].iter().enumerate().skip(t0 + 2_000) {
        let sine = |start: usize, hz: f64| {
            (std::f64::consts::TAU * hz * (frame - start) as f64 / 48_000.).sin()
        };
        let (start, hz) = if frame < repeat {
            (t0, 440.)
        } else {
            (repeat, 880.)
        };
        let predicted =
            0.25 * sine(start, hz) + hz * 0.0001 + 0.15 * sine(t0, 330.) + 0.20 * sine(t0, 554.);
        assert!(
            (sample - predicted).abs() < 0.0001,
            "frame {frame}, repeat {repeat}: {sample} vs {predicted}"
        );
    }
    let dft_mag = |slice: &[f64], freq: f64| -> f64 {
        let sr = 48_000.0;
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, &s) in slice.iter().enumerate() {
            let phase = 2.0 * std::f64::consts::PI * freq * (i as f64) / sr;
            re += s * phase.cos();
            im -= s * phase.sin();
        }
        (re * re + im * im).sqrt() / (slice.len() as f64)
    };
    let first_cycle = &samples[t0 + 2_000..t0 + 10_000];
    let second_cycle = &samples[t0 + 26_000..t0 + 34_000];
    assert!(
        dft_mag(first_cycle, 440.0) > 0.05,
        "missing 440 Hz in first cycle"
    );
    assert!(
        dft_mag(first_cycle, 330.0) > 0.03,
        "missing 330 Hz on Track 2"
    );
    assert!(
        dft_mag(first_cycle, 554.0) > 0.03,
        "missing 554 Hz one-shot"
    );
    assert!(
        dft_mag(first_cycle, 880.0) < 0.02,
        "unexpected 880 Hz in first cycle"
    );
    assert!(
        dft_mag(first_cycle, 660.0) < 0.02,
        "unexpected 660 Hz in first cycle"
    );
    for (idx, chunk) in samples[t0 + 22_000..t0 + 26_000].chunks(512).enumerate() {
        let peak = chunk.iter().map(|s| s.abs()).fold(0.0_f64, f64::max);
        assert!(
            peak > 0.05,
            "silence gap at repeat wrap chunk {idx}: {peak}"
        );
    }
    assert!(
        dft_mag(second_cycle, 880.0) > 0.05,
        "missing 880 Hz after repeat"
    );
    assert!(
        dft_mag(second_cycle, 440.0) < 0.02,
        "440 Hz still playing after repeat"
    );
    assert!(dft_mag(second_cycle, 330.0) > 0.03, "Track 2 stopped");
    assert!(
        dft_mag(second_cycle, 554.0) > 0.03,
        "one-shot did not finish at 554 Hz"
    );
    assert!(
        dft_mag(second_cycle, 660.0) < 0.02,
        "one-shot changed mid-play"
    );
    // The 1.5 beat one-shot ends at frame 36,000. Leave room for release.
    let after_hit = &samples[t0 + 38_000..t0 + 46_000];
    assert!(dft_mag(after_hit, 554.) < 0.02, "one-shot did not end");
    assert!(dft_mag(after_hit, 660.) < 0.02, "one-shot restarted");
    assert!(dft_mag(after_hit, 880.) > 0.05 && dft_mag(after_hit, 330.) > 0.03);
}
