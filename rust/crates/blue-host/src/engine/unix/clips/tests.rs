use super::*;
use crate::engine::shared::wire::{Readiness, Receipt};

fn base_session() -> Session {
    Session {
        gain_clock: None,
        mixed: None,
        media: None,
        owner: Owner {
            session: 1,
            generation: 1,
        },
        revision: 1,
        wire_revision: 2,
        orchestra: None,
        next_wire_revision: 3,
        tracks: vec![1],
        clips: HashMap::from([(1, 1)]),
        retained_clips: vec![],
        rate: 48_000.,
        quantum: 64,
        limits: Limits {
            bytes: 4 * 1024 * 1024,
            events: 8192,
            pending: 4,
            commands: 8,
            due: 16,
            wraps: 1,
            voices: 128,
            terminal: 32,
            generations: 2,
            tracks: 16,
            clips: 16,
            readers: 0,
            records: 32,
        },
        record: 1,
        frame: 0,
        clock: ObservedClock::default(),
        score_range: None,
        next_id: 2,
        issued: HashMap::new(),
        tx: SharedAuditionState::default(),
    }
}

#[test]
fn inserted_gain_requires_the_original_project_clock_even_after_clip_refresh() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../tests/fixtures/clips-launcher.blue");
    assert!(doc.load_xml(xml, "launcher.blue", "gain-clock").ok);
    let (mut score, _) = doc.prepare_clips(false, Default::default()).unwrap();
    let mut session = base_session();
    session.gain_clock = GainClock::from_score(&score);
    assert!(session.supports_gain(48000, 64));
    assert!(!session.supports_gain(44100, 64));
    assert!(!session.supports_gain(48000, 32));
    session.tx.active_candidate = Some(1);
    assert!(!session.supports_gain(48000, 64));
    session.tx.active_candidate = None;
    score.compiled_graph = None;
    score.startup.csd_text.clear();
    score.clips[0].events[0].pfields[0] = 3.;
    session.wire_revision += 1;
    // A new run, park and relaunch on the same performer retain the
    // original beat domain independently of transport participation.
    session.clock.launcher = true;
    session.clock.run += 1;
    assert!(session.supports_gain(48000, 64));
    let next_run = session.clock.run + 1;
    sync_project_clock(&mut session, next_run);
    assert!(session.supports_gain(48000, 64));
    session.clock.launcher = true;
    session.clock.run += 1;
    assert!(
        session
            .refreshed_gain_clock(&score, true)
            .unwrap()
            .is_some()
    );
    let mut changed = score.clone();
    changed.tempo[0].bpm *= 2.;
    assert!(session.refreshed_gain_clock(&changed, true).is_err());
    changed = score.clone();
    changed.revision += 1;
    assert!(session.refreshed_gain_clock(&changed, true).is_err());
    changed = score.clone();
    changed.document.push('x');
    assert!(session.refreshed_gain_clock(&changed, true).is_err());
    changed = score.clone();
    changed.start_beat += 1.;
    assert!(session.refreshed_gain_clock(&changed, true).is_err());
    assert!(session.supports_gain(48000, 64));
    session.gain_clock = session.refreshed_gain_clock(&changed, false).unwrap();
    assert!(!session.supports_gain(48000, 64));
    assert!(
        session
            .refreshed_gain_clock(&score, false)
            .unwrap()
            .is_none()
    );
}

#[test]
fn negotiated_track_limit_declines_before_publication() {
    let mut doc = blue_data::project::ProjectDocument::default();
    let xml = include_str!("../../../../tests/fixtures/clips-launcher.blue");
    assert!(doc.load_xml(xml, "launcher.blue", "limits").ok);
    let (mut score, _) = doc.prepare_clips(false, Default::default()).unwrap();
    let mut session = base_session();
    session.limits.tracks = 128;
    let encode = |score: &PreparedClipScore| {
        wire::publish_clips(
            session.owner,
            session.wire_revision,
            score,
            None,
            session.limits,
        )
    };
    score.tracks = (1..=128).collect();
    encode(&score).unwrap();
    score.tracks.push(129);
    let prepared = encode(&score).map(|payload| (session, payload));
    let result = publish_prepared(prepared, |_, _| panic!("must not publish"));
    assert!(matches!(result, Err(EngineError::UnsupportedCapability(_))));
}

#[test]
fn refusal_after_publication_never_permits_another_launch() {
    let result = publish_prepared(Ok((base_session(), vec![])), |_, _| {
        Err(EngineError::UnsupportedCapability("late routing refusal"))
    });
    assert!(matches!(
        result,
        Err(EngineError::Protocol("late routing refusal"))
    ));
}

fn poll() -> ClipSessionState {
    use crate::engine::ClipTrackState;
    let session = base_session();
    ClipSessionState {
        frame: 64,
        run_token: 1,
        beat: 0.,
        pass: 0,
        applied_revision: 1,
        applied_wire_revision: 2,
        limits: ClipLimits::default(),
        retained_clips: vec![11],
        commands_in_flight: false,
        sample_rate: session.rate,
        ksmps: session.quantum,
        transport: ScheduledTransport::Playing,
        score_participating: true,
        audition_active: false,
        loop_range: None,
        tracks: vec![ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(11),
            pending: None,
            phase_frames: None,
        }],
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }
}

#[test]
fn failed_saved_send_bootstrap_retires_the_parked_worker_before_handoff() {
    use crate::engine::{
        Command, Curve, CurveKind, Delivery, DynamicMixerControl, test_engine_session,
    };
    use blue_data::project::{DynamicMixerKind, DynamicMixerTarget};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::sync_channel,
    };
    let target = DynamicMixerTarget {
        owner: "source-send".into(),
        parameter_id: "gain".into(),
        token: 1024,
        incarnation: 1,
        amount: 0.375,
        kind: DynamicMixerKind::Send,
    };
    let curve = || Curve {
        kind: CurveKind::Linear,
        resolution: "-1".into(),
        points: vec![(0., 0.125), (2., 0.75)],
    };
    for receipt in [
        None,
        Some(DynamicMixerTarget {
            owner: "other".into(),
            ..target.clone()
        }),
        Some(DynamicMixerTarget {
            incarnation: 2,
            ..target.clone()
        }),
    ] {
        let (tx, rx) = sync_channel(1);
        let mut session = test_engine_session(tx);
        session.dynamic_controls =
            receipt.map(|value| vec![DynamicMixerControl(Arc::new(value))].into());
        let dropped = session.dropped.clone();
        drop(rx); // A poll would produce Worker instead of Protocol.
        assert!(matches!(
            session.install_saved_sends(
                1,
                std::slice::from_ref(&target),
                vec![(&target, curve())],
                &AtomicBool::new(false)
            ),
            Err(EngineError::Protocol(_))
        ));
        assert!(dropped.load(Ordering::Acquire));
    }
    #[derive(Clone, Copy, Debug)]
    enum Fault {
        Playing,
        Unsupported,
        Rejected,
        SecondRejected,
        Uncertain,
        Cancelled,
        Stale,
    }
    for fault in [
        Fault::Playing,
        Fault::Unsupported,
        Fault::Rejected,
        Fault::SecondRejected,
        Fault::Uncertain,
        Fault::Cancelled,
        Fault::Stale,
    ] {
        let (tx, rx) = sync_channel(1);
        let mut session = test_engine_session(tx);
        let cancelled = Arc::new(AtomicBool::new(false));
        let retire = cancelled.clone();
        let dropped = session.dropped.clone();
        let handle = DynamicMixerControl(Arc::new(target.clone()));
        let first = DynamicMixerTarget {
            owner: "pre-send".into(),
            parameter_id: "pre-gain".into(),
            token: 1025,
            ..target.clone()
        };
        let mut curves = vec![(&target, curve())];
        let mut controls = vec![handle.clone()];
        if matches!(fault, Fault::SecondRejected) {
            curves.insert(0, (&first, curve()));
        }
        // Rejected has an independently manual first receipt. The
        // attempted write must still name the second receipt below.
        if matches!(fault, Fault::Rejected | Fault::SecondRejected) {
            controls.insert(0, DynamicMixerControl(Arc::new(first.clone())));
        }
        let targets: Vec<_> = controls.iter().map(|c| c.target().clone()).collect();
        session.dynamic_controls = Some(controls.into());
        let worker = thread::spawn(move || {
            let state = |playing: bool, stale: bool| {
                let Command::ClipsState(reply) = rx.recv().unwrap() else {
                    panic!("expected a poll")
                };
                let mut snapshot = poll();
                if !playing {
                    snapshot.transport = ScheduledTransport::Parked;
                    snapshot.score_participating = false;
                    snapshot.tracks.clear();
                }
                if stale {
                    snapshot.applied_revision += 1;
                }
                reply.send(Ok((snapshot, None))).unwrap();
            };
            state(matches!(fault, Fault::Playing), false);
            if matches!(fault, Fault::SecondRejected) {
                let Command::Delivery(Delivery::RouteAutomation(bound, Some(_)), reply) =
                    rx.recv().unwrap()
                else {
                    panic!("missing first curve")
                };
                assert_eq!(bound.target().token, 1025);
                reply.send(Ok(())).unwrap();
                state(false, false);
            }
            if !matches!(fault, Fault::Playing) {
                let Command::Delivery(Delivery::RouteAutomation(bound, Some(definition)), reply) =
                    rx.recv().unwrap()
                else {
                    panic!("expected only a saved Send curve")
                };
                assert!(Arc::ptr_eq(&bound.0, &handle.0));
                assert_eq!(definition.points, curve().points);
                let result = match fault {
                    Fault::Playing => unreachable!(),
                    Fault::Unsupported => Err(DeliveryError::Unsupported),
                    Fault::Rejected | Fault::SecondRejected => {
                        Err(DeliveryError::Rejected("full".into()))
                    }
                    Fault::Uncertain => Err(DeliveryError::Unresolved(EngineError::WrongPeer)),
                    Fault::Cancelled => {
                        retire.store(true, Ordering::Release);
                        Ok(())
                    }
                    Fault::Stale => Ok(()),
                };
                reply.send(result).unwrap();
                if matches!(fault, Fault::Cancelled | Fault::Stale) {
                    state(false, true);
                }
            }
            assert!(rx.recv().is_err(), "unexpected command after failure");
        });
        let error = session
            .install_saved_sends(1, &targets, curves, &cancelled)
            .err()
            .unwrap();
        assert!(dropped.load(Ordering::Acquire));
        worker.join().unwrap();
        assert!(
            matches!(
                (fault, &error),
                (
                    Fault::Playing | Fault::Unsupported | Fault::Stale,
                    EngineError::Protocol(_)
                ) | (
                    Fault::Rejected | Fault::SecondRejected,
                    EngineError::Rejected { .. }
                ) | (Fault::Uncertain, EngineError::WrongPeer)
                    | (Fault::Cancelled, EngineError::Cancelled)
            ),
            "{fault:?}: {error}"
        );
    }
}

#[test]
fn observed_commands_require_the_latest_poll_of_the_same_session() {
    use crate::engine::{Command, test_engine_session};
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let mut first = test_engine_session(tx.clone());
    let mut second = test_engine_session(tx);
    let worker = std::thread::spawn(move || {
        for turn in 0..4 {
            if turn == 3 {
                let Command::PublishClipsRevision(_, _, answer) = rx.recv().unwrap() else {
                    panic!("expected a publication")
                };
                answer.send(Err(DeliveryError::Fenced)).unwrap();
            }
            let Command::ClipsState(answer) = rx.recv().unwrap() else {
                panic!("unexpected command")
            };
            answer.send(Ok((poll(), None))).unwrap();
        }
    });
    let (a, _) = first.observe_clips_with_meters().unwrap();
    let b = first.observe_clips().unwrap();
    let foreign = second.observe_clips().unwrap();
    let mut doc = blue_data::project::ProjectDocument::default();
    assert!(
        doc.load_xml(
            include_str!("../../../../../../fixtures/scheduled-piano-roll.blue"),
            "score.blue",
            "poll"
        )
        .ok
    );
    let graph = doc.prepare_scheduled_score().unwrap().into();
    assert!(matches!(
        second.publish_clips_revision(graph, None),
        Err(DeliveryError::Fenced)
    ));
    assert!(matches!(
        second.stop_observed_clip(1, 11, foreign.clone()),
        Err(DeliveryError::Fenced)
    ));
    let other = second.observe_clips().unwrap();
    worker.join().unwrap();
    for stale in [a, foreign, other] {
        assert!(matches!(
            first.stop_observed_clip(1, 11, stale),
            Err(DeliveryError::Fenced)
        ));
    }
    // Only this poll can reach the now-disconnected command channel.
    assert!(matches!(
        first.stop_observed_clip(1, 11, b.clone()),
        Err(DeliveryError::Unresolved(_))
    ));
    assert!(matches!(
        first.stop_observed_clip(1, 11, b),
        Err(DeliveryError::Fenced)
    ));
}

#[test]
fn pending_fence_checks_the_second_snapshot_even_when_the_instance_is_reused() {
    use crate::engine::{ClipChange, ClipGrid, ClipMember, ClipPending, ClipTrackState};
    let session = base_session();
    let mut observed = poll();
    let mut before = Snapshot {
        readiness: Readiness::Ready,
        owner: session.owner,
        accepted: 2,
        applied: 2,
        frame: 128,
        last_command: 9,
        run: 1,
        beat: 0.1,
        pass: 0,
        transport: ScheduledTransport::Playing,
        participating: true,
        rate: session.rate,
        quantum: session.quantum,
        limits: session.limits,
        commands: vec![],
        overflow: false,
        records: vec![],
        track_keys: vec![1],
        score_tracks_only: false,
        score_readers: None,
        clip_tracks: observed.tracks.clone(),
        clip_retirement: Some(9),
        retained_clips: vec![11],
        clip_commands: vec![],
        clip_records: vec![],
    };
    let stop = ClipAction::StopClip {
        track: 1,
        instance: 11,
    };
    let scene = |source| {
        ClipAction::Reserve(
            vec![ClipChange {
                track_key: 1,
                source,
                entry: ClipEntry::FromStart,
            }],
            ClipGrid::Immediate,
            true,
        )
    };
    assert!(
        pending_fence(&observed, &before, &stop, false)
            .unwrap()
            .is_empty()
    );
    before.clip_retirement = Some(8);
    assert!(matches!(
        pending_fence(&observed, &before, &stop, true),
        Err(DeliveryError::Fenced)
    ));
    before.clip_retirement = Some(9);
    before.clip_records.push((
        7,
        ClipDetails {
            proof: Receipt {
                kind: 8,
                code: ResultCode::Applied,
                identity: 9,
                run: 1,
                revision: 2,
                reason: 0,
                effective: Some((128, 1)),
            },
            crossing: None,
            target: None,
            loop_range: None,
            members: vec![ClipMember {
                track_key: 1,
                source: ClipSource::Clip(11),
                entry_beat: 0.,
            }],
        },
        0,
    ));
    for action in [
        &stop,
        &scene(ClipSource::Stopped),
        &scene(ClipSource::Score),
        &scene(ClipSource::Clip(11)),
    ] {
        assert!(matches!(
            pending_fence(&observed, &before, action, true),
            Err(DeliveryError::Fenced)
        ));
    }
    before.clip_records[0].1.members[0].track_key = 2;
    assert!(
        pending_fence(&observed, &before, &stop, false)
            .unwrap()
            .is_empty()
    );
    observed.tracks[0].pending = Some(ClipPending {
        command_id: 10,
        source: ClipSource::Clip(11),
        crossing: None,
    });
    assert!(matches!(
        pending_fence(&observed, &before, &stop, true),
        Err(DeliveryError::Fenced)
    ));
    before.last_command = 10;
    before.clip_retirement = Some(10);
    before.clip_records.clear();
    observed.tracks.push(ClipTrackState {
        track_key: 2,
        source: ClipSource::Score,
        pending: None,
        phase_frames: None,
    });
    before.clip_tracks.clone_from(&observed.tracks);
    let mixed = ClipAction::Reserve(
        [2, 1]
            .map(|track_key| ClipChange {
                track_key,
                source: ClipSource::Stopped,
                entry: ClipEntry::FromStart,
            })
            .to_vec(),
        ClipGrid::Immediate,
        true,
    );
    assert_eq!(
        pending_fence(&observed, &before, &mixed, true).unwrap(),
        vec![0, 10]
    );
    assert!(matches!(
        pending_fence(&observed, &before, &stop, false),
        Err(DeliveryError::Unsupported)
    ));
    assert_eq!(
        pending_fence(&observed, &before, &stop, true).unwrap(),
        vec![10]
    );
}

#[test]
fn verify_snapshot_accepts_publish_record_and_mixed_revision_commands() {
    let mut session = base_session();
    // Command 1 was issued on wire revision 2 before graph moved to 3.
    session.issued.insert(
        1,
        Issued {
            action: ClipAction::StopAll(crate::engine::ClipGrid::Immediate),
            revision: 2,
            run: 0,
            frame: 0,
            parked: false,
            crossing: None,
        },
    );
    // Graph revision 3 is now applied.
    session.wire_revision = 3;
    session.next_wire_revision = 4;

    let publish_proof = Receipt {
        kind: 0,
        code: ResultCode::Applied,
        identity: 3,
        run: 0,
        revision: 3,
        reason: 0,
        effective: Some((64, 0)),
    };
    let old_command_proof = Receipt {
        kind: 11,
        code: ResultCode::Applied,
        identity: 1,
        run: 0,
        revision: 2,
        reason: 0,
        effective: Some((128, 0)),
    };
    let snapshot = Snapshot {
        readiness: Readiness::Ready,
        owner: session.owner,
        accepted: 3,
        applied: 3,
        frame: 128,
        last_command: 1,
        run: 0,
        beat: 0.,
        pass: 0,
        transport: ScheduledTransport::Parked,
        participating: false,
        rate: 48_000.,
        quantum: 64,
        limits: session.limits,
        commands: vec![old_command_proof],
        overflow: false,
        records: vec![(2, publish_proof), (3, old_command_proof)],
        track_keys: vec![1],
        score_tracks_only: false,
        score_readers: None,
        clip_tracks: vec![],
        clip_retirement: Some(1),
        retained_clips: vec![1],
        clip_commands: vec![ClipDetails {
            proof: old_command_proof,
            crossing: None,
            target: None,
            members: vec![],
            loop_range: None,
        }],
        clip_records: vec![
            (
                2,
                ClipDetails {
                    proof: publish_proof,
                    crossing: None,
                    target: None,
                    members: vec![],
                    loop_range: None,
                },
                0,
            ),
            (
                3,
                ClipDetails {
                    proof: old_command_proof,
                    crossing: None,
                    target: None,
                    members: vec![],
                    loop_range: None,
                },
                0,
            ),
        ],
    };
    assert!(session.verify_snapshot(&snapshot).is_ok());
    // Valid receipts that arrived between observations still belong to
    // the caller. Preserve the cursor even when no Track is pending.
    assert!(matches!(
        session.publication_clock(&snapshot),
        Err(DeliveryError::Fenced)
    ));
    let mut observed = snapshot;
    observed.clip_records.clear();
    observed.records.clear();
    assert!(session.publication_clock(&observed).is_ok());
    // Retained results alone do not fence refresh, but a rewritten
    // crossing proof must never be accepted on the current revision.
    observed.clip_commands[0].proof.revision = session.wire_revision;
    assert!(matches!(
        session.publication_clock(&observed),
        Err(DeliveryError::Unresolved(_))
    ));

    // Recreate the earlier, consumed Stop All before it crossed.
    session.wire_revision = 2;
    observed.accepted = 2;
    observed.applied = 2;
    observed.clip_commands.clear();
    observed.commands.clear();
    observed.clip_tracks.push(crate::engine::ClipTrackState {
        track_key: 1,
        source: ClipSource::Clip(1),
        pending: Some(crate::engine::ClipPending {
            command_id: 1,
            source: ClipSource::Stopped,
            crossing: None,
        }),
        phase_frames: None,
    });
    assert!(matches!(
        session.publication_clock(&observed),
        Err(DeliveryError::Fenced)
    ));
    observed.clip_tracks[0].pending = None;
    assert!(session.publication_clock(&observed).is_ok());
}

#[test]
fn publish_reply_and_readback_handle_rejected_stale_owner_and_timeout_safely() {
    let details = |code, reason, revision| ClipDetails {
        proof: Receipt {
            kind: 0,
            code,
            identity: revision,
            run: 0,
            revision,
            reason,
            effective: None,
        },
        crossing: None,
        target: None,
        members: vec![],
        loop_range: None,
    };
    assert!(matches!(
        classify_publish_reply(3, Ok(details(ResultCode::Ready, 0, 3))),
        PublishReplyOutcome::Proceed(PublishAdmission::Admitted)
    ));
    assert!(matches!(
        classify_publish_reply(3, Ok(details(ResultCode::Applied, 0, 3))),
        PublishReplyOutcome::Proceed(PublishAdmission::ReportedApplied)
    ));
    assert!(matches!(
        classify_publish_reply(3, Ok(details(ResultCode::Rejected, 0, 3))),
        PublishReplyOutcome::Rejected(_)
    ));
    assert!(matches!(
        classify_publish_reply(3, Ok(details(ResultCode::Stale, 1, 3))),
        PublishReplyOutcome::Rejected(_)
    ));
    // STALE_OWNER (reason == 2) must fail closed as Unresolved.
    assert!(matches!(
        classify_publish_reply(3, Ok(details(ResultCode::Stale, 2, 3))),
        PublishReplyOutcome::Unresolved(_)
    ));
    // Timeout must go through standby switch + readback, never direct rejection.
    assert!(matches!(
        classify_publish_reply(3, Err(EngineError::Timeout("timed out"))),
        PublishReplyOutcome::Timeout(_)
    ));

    let session = base_session();
    let make_snap = |accepted, applied, records| Snapshot {
        readiness: Readiness::Ready,
        owner: session.owner,
        accepted,
        applied,
        frame: 128,
        last_command: 0,
        run: 0,
        beat: 0.,
        pass: 0,
        transport: ScheduledTransport::Parked,
        participating: false,
        rate: 48_000.,
        quantum: 64,
        limits: session.limits,
        commands: vec![],
        overflow: false,
        records,
        track_keys: vec![1],
        score_tracks_only: false,
        score_readers: None,
        clip_tracks: vec![],
        clip_retirement: Some(0),
        retained_clips: vec![],
        clip_commands: vec![],
        clip_records: vec![],
    };

    // Timeout (Unknown) stays Pending on old_revision instead of assuming rejection.
    let mut unknown = PublishAdmission::Unknown;
    assert_eq!(
        confirm_clip_publication(&make_snap(2, 2, vec![]), 3, 2, &mut unknown).unwrap(),
        ClipPollOutcome::Pending
    );
    // Once engine accepts rev 3, Unknown promotes to Admitted.
    assert_eq!(
        confirm_clip_publication(&make_snap(3, 2, vec![]), 3, 2, &mut unknown).unwrap(),
        ClipPollOutcome::Pending
    );
    assert_eq!(unknown, PublishAdmission::Admitted);
    // Boundary rejection reverts accepted back to old_revision -> Rejected.
    assert!(matches!(
        confirm_clip_publication(&make_snap(2, 2, vec![]), 3, 2, &mut unknown).unwrap(),
        ClipPollOutcome::Rejected(_)
    ));
    // Applied without adoption record fails closed as Unresolved.
    let mut admitted = PublishAdmission::Admitted;
    assert!(matches!(
        confirm_clip_publication(&make_snap(3, 3, vec![]), 3, 2, &mut admitted),
        Err(DeliveryError::Unresolved(_))
    ));
    // Applied with adoption record succeeds.
    let record = (
        2,
        Receipt {
            kind: 0,
            code: ResultCode::Applied,
            identity: 3,
            run: 0,
            revision: 3,
            reason: 0,
            effective: Some((128, 0)),
        },
    );
    assert_eq!(
        confirm_clip_publication(&make_snap(3, 3, vec![record]), 3, 2, &mut admitted).unwrap(),
        ClipPollOutcome::Applied
    );
}
