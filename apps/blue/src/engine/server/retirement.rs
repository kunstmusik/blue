//! Exercise real GPUI window ownership and server generation serialization
//! with a controlled producer in place of the native engine.
use super::*;
use crate::{project::ProjectEditor, test_support};
use gpui_kit::{self as gpui, Entity, TestAppContext};
use std::sync::{Weak, mpsc};

struct Probe {
    id: u64,
    cancelled: Arc<AtomicBool>,
    status: Weak<Mutex<Observation>>,
    layout: Weak<MeterLayout>,
    ready: mpsc::Receiver<()>,
    release: mpsc::Sender<()>,
    drained: mpsc::Receiver<()>,
}

impl Probe {
    fn start(player: &Entity<Player>, cx: &mut TestAppContext) -> Self {
        cx.update(|cx| {
            player.update(cx, |p, cx| {
                assert!(!p.active() && p.monitor.is_none());
                let (requests, published) = p.install_test_ordinary_run(true).unwrap();
                let id = p.ordinary_pause_status().unwrap().run;
                let meters = MeterPass::new(
                    MeterLayout::new(
                        "study".into(),
                        1,
                        1,
                        vec![MeterStrip {
                            csd_key: "0".into(),
                            strip_id: "master".into(),
                        }],
                    )
                    .unwrap(),
                    id,
                );
                let MeterObservation::Unavailable { layout, .. } = meters.consume() else {
                    unreachable!()
                };
                let run = p.server.as_mut().unwrap();
                let cancelled = run.token();
                let current = run.current.clone();
                let status = Arc::downgrade(&current);
                let (started, ready) = mpsc::channel();
                let (release, retire) = mpsc::channel();
                let (done, drained) = mpsc::channel();
                run.worker = Some(
                    spawn_worker("controlled-score", p.generation.clone(), move || {
                        let publish = |elapsed, sequence| {
                            meters
                                .publish(&blue_host::engine::MeterWindow {
                                    sequence,
                                    lanes: vec![[0.25, 0.5, 0.5]],
                                })
                                .unwrap();
                            *current.lock().unwrap() = Observation {
                                epoch: sequence,
                                elapsed: Some(elapsed),
                                meters: Metering::Active(meters.clone()),
                            };
                        };
                        publish(0.5, 1);
                        // Release is explicit. The watchdog only breaks a deadlock
                        // if Stop ever starts waiting on the worker it is retiring.
                        if started.send(()).is_err()
                            || retire.recv_timeout(Duration::from_secs(30)).is_err()
                        {
                            return Ok(());
                        }
                        // Simulate a late engine reply after Stop has detached the run.
                        finish_pause_state(&published, true);
                        publish(9., 2);
                        assert!(matches!(
                            requests.try_recv(),
                            Err(mpsc::TryRecvError::Disconnected)
                        ));
                        drop((requests, published, current, meters));
                        let _ = done.send(());
                        Ok(())
                    })
                    .unwrap(),
                );
                p.monitor_run(cx);
                Self {
                    id,
                    cancelled,
                    status,
                    layout: Arc::downgrade(&layout),
                    ready,
                    release,
                    drained,
                }
            })
        })
    }

    fn check(&self, player: &Entity<Player>, cx: &mut TestAppContext) {
        cx.update(|cx| {
            player.update(cx, |p, _| {
                assert!(matches!(
                    p.generation.try_lock(),
                    Err(std::sync::TryLockError::WouldBlock)
                ));
                assert!(p.monitor.is_some() && !self.cancelled.load(Ordering::Acquire));
                let pause = p.ordinary_pause_status().unwrap();
                assert_eq!(pause.run, self.id);
                assert!(!pause.paused);
                assert_eq!(p.elapsed(), Some(0.5));
                let MeterObservation::Data(frame) = p.consume_meters() else {
                    panic!("lost current meters")
                };
                assert_eq!((frame.pass.run, frame.sequence), (self.id, 1));
            })
        });
    }

    fn drain(self) {
        assert!(self.cancelled.load(Ordering::Acquire));
        self.release.send(()).unwrap();
        self.drained
            .recv_timeout(Duration::from_secs(30))
            .expect("controlled playback worker did not advance");
        assert_eq!(self.status.strong_count(), 0);
        assert_eq!(self.layout.strong_count(), 0);
    }
}

#[gpui::test]
fn two_projects_retire_every_run_without_adopting_delayed_replies(cx: &mut TestAppContext) {
    test_support::init(cx);
    let (first, mut a) = test_support::open(cx, ProjectEditor::untitled().into());
    let (second, mut b) = test_support::open(cx, ProjectEditor::untitled().into());
    let players = cx.read(|cx| {
        [
            first.read(cx).script_player(),
            second.read(cx).script_player(),
        ]
    });
    let owners = [first.downgrade(), second.downgrade()];
    let retained_players = players.each_ref().map(|p| p.downgrade());
    let locks = cx.read(|cx| players.each_ref().map(|p| p.read(cx).generation.clone()));
    assert!(!Arc::ptr_eq(&locks[0], &locks[1]));
    let mut runs = players.each_ref().map(|p| Probe::start(p, cx));
    for run in &runs {
        run.ready
            .recv_timeout(Duration::from_secs(30))
            .expect("controlled playback worker did not advance");
    }
    // Let the monitor's own timer adopt the first published status.
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(40));
    cx.run_until_parked();
    for index in [0, 1, 0, 1] {
        for (run, p) in runs.iter().zip(&players) {
            run.check(p, cx);
        }
        let player = &players[index];
        cx.update(|cx| player.update(cx, |p, _| p.stop()));
        let retired = std::mem::replace(&mut runs[index], Probe::start(player, cx));
        // Replay is installed before the old generation can release its last reply.
        assert_ne!(retired.id, runs[index].id);
        cx.update(|cx| {
            player.update(cx, |p, _| {
                assert!(Arc::ptr_eq(&p.generation, &locks[index]));
                assert!(
                    p.command_ordinary_pause(retired.id, OrdinaryPauseCommand::Pause)
                        .is_err()
                );
                assert!(p.ordinary_pause_status().unwrap().pending.is_none());
            })
        });
        retired.drain();
        runs[index]
            .ready
            .recv_timeout(Duration::from_secs(30))
            .expect("controlled playback worker did not advance");
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(40));
        cx.run_until_parked();
    }
    let [left, right] = runs;
    left.check(&players[0], cx);
    a.update(|window, _| window.remove_window());
    cx.run_until_parked();
    left.drain();
    right.check(&players[1], cx);
    b.update(|window, _| window.remove_window());
    cx.run_until_parked();
    right.drain();
    cx.read(|cx| {
        for player in &players {
            let p = player.read(cx);
            assert!(!p.active() && p.monitor.is_none());
            assert!(matches!(p.consume_meters(), MeterObservation::Idle));
        }
    });
    // Closing a retained workbench stops its monitor immediately. Releasing the
    // roots must also release their observers without pinning either Player.
    cx.update(|_| drop((first, second, players)));
    cx.run_until_parked();
    assert!(owners.iter().all(|owner| owner.upgrade().is_none()));
    assert!(
        retained_players
            .iter()
            .all(|player| player.upgrade().is_none())
    );
}

#[test]
fn observation_fault_retires_only_its_pass_and_ignores_late_updates() {
    for transport in [false, true] {
        let mut player = Player::default();
        let (_, pause) = player.install_test_ordinary_run(true).unwrap();
        let run = player.server.as_ref().unwrap();
        let cancelled = run.token();
        let old = run.current.clone();
        let fault = std::panic::catch_unwind(|| {
            if transport {
                let _guard = pause.lock().unwrap();
                panic!("fault in Pause");
            }
            let mut state = old.lock().unwrap();
            state.elapsed = Some(19.0);
            panic!("fault in playback observation");
        });
        assert!(fault.is_err());
        player.poll_server();
        assert!(player.failed && player.server.is_none());
        assert!(cancelled.load(Ordering::Acquire));
        assert!(player.elapsed().is_none());
        assert!(player.failure().unwrap().contains("observation failed"));
        let (_, next) = player.install_test_ordinary_run(true).unwrap();
        player
            .server
            .as_ref()
            .unwrap()
            .current
            .lock()
            .unwrap()
            .elapsed = Some(1.5);
        if transport {
            old.lock().unwrap().elapsed = Some(88.0);
        } else {
            finish_pause_state(&pause, true);
        }
        player.poll_server();
        assert_eq!(player.position, Some(1.5));
        assert!(!next.lock().unwrap().paused);
        assert!(
            !player
                .server
                .as_ref()
                .unwrap()
                .token()
                .load(Ordering::Acquire)
        );
        player.stop();
    }
}

#[test]
fn machine_apply_compilation_is_cancelled_on_worker_success_and_failure() {
    let mut document = ProjectDocument::default();
    let xml = test_support::machine_project();
    assert!(document.load_xml(&xml, "apply.blue", "apply").ok);
    let target = document
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == blue_data::project::ObjectPropertiesKind::Machine)
        .unwrap()
        .id;
    use blue_data::project::{
        MachineEdit, MachineTextChange, MachineTextField, ProjectOperation, SoundObjectEdit,
    };
    let startup = document.clone();
    let patch = document.sound_object_patch(
        target.clone(),
        SoundObjectEdit::Machine {
            edit: MachineEdit::SetTexts {
                changes: vec![MachineTextChange {
                    field: MachineTextField::InstrumentText,
                    value: "outs 0, 0".into(),
                }],
            },
        },
    );
    document
        .submit(ProjectOperation::SoundObject(patch))
        .unwrap()
        .unwrap();
    for failed in [false, true] {
        let mut player = Player::default();
        player.enable_apply_test(&startup);
        let old = player.begin_machine_apply(&document, &target).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        player.register_machine_apply_cancel(old.request(), cancel.clone(), [false; 4]);

        // Stand in for a host already past the initial run check. Hold its
        // reply until another Apply for exactly the same source is pending.
        let (started, ready) = mpsc::sync_channel(0);
        let (release, resume) = mpsc::sync_channel(0);
        let host_flag = cancel.clone();
        let host = thread::spawn(move || {
            assert!(!host_flag.load(Ordering::Acquire));
            started.send(()).unwrap();
            resume.recv().unwrap();
            host_flag.load(Ordering::Acquire)
        });
        ready.recv().unwrap();
        let worker = thread::spawn(move || {
            if failed {
                Err("injected playback failure".into())
            } else {
                Ok(())
            }
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        while !worker.is_finished() {
            assert!(Instant::now() < deadline, "playback worker stalled");
            thread::yield_now();
        }
        player.server.as_mut().unwrap().worker = Some(worker);
        player.poll_server();
        assert!(!player.active());
        assert_eq!(player.failed, failed);
        assert_eq!(
            player.outcome.as_deref(),
            Some(if failed { "Failed" } else { "Finished" })
        );
        assert!(old.cancelled().load(Ordering::Acquire));
        assert!(cancel.load(Ordering::Acquire));
        assert!(player.machine_apply_cancels.is_empty());

        player.enable_apply_test(&startup);
        let fresh = player.begin_machine_apply(&document, &target).unwrap();
        let pending = Arc::new(AtomicBool::new(false));
        player.register_machine_apply_cancel(fresh.request(), pending.clone(), [false; 4]);
        release.send(()).unwrap();
        assert!(host.join().unwrap(), "host did not observe cancellation");
        player.finish_machine_apply(old, Some(&document), Err("late failure".into()));
        assert_eq!(
            player.machine_apply_status(&document, &target),
            MachineApplyStatus::Applying
        );
        assert!(!pending.load(Ordering::Acquire));
        player.stop();
        assert!(pending.load(Ordering::Acquire));
    }
}

#[test]
fn failed_live_queue_cannot_pause_or_target_the_next_score() {
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(
        document
            .load_xml(test_support::SINE, "score.blue", "retire")
            .ok
    );
    let saved = document.project().unwrap().save_xml();
    let mut player = Player::default();
    player.enable_preview_test(&document);
    let (requests, _) = player.install_test_ordinary_run(true).unwrap();
    let run = player.ordinary_pause_status().unwrap().run;
    let queue = player.live.as_ref().unwrap().queue();
    let fault = queue.fail();
    assert_eq!(
        player.command_ordinary_pause(run, OrdinaryPauseCommand::Pause),
        Err(fault.clone())
    );
    assert!(requests.try_recv().is_err());
    player.poll_server();
    assert_eq!(player.failure(), Some(fault.as_str()));
    assert!(player.live.is_none() && player.server.is_none());
    assert_eq!(document.project().unwrap().save_xml(), saved);
    player.enable_preview_test(&document);
    let _next = player.install_test_ordinary_run(true).unwrap();
    queue.notify("stale");
    player.poll_server();
    assert!(player.live.as_ref().unwrap().queue().check().is_ok());
    assert!(!player.messages().contains("stale"));
}

#[test]
fn worker_unwind_releases_the_generation_for_an_already_waiting_replay() {
    let generation = Arc::new(Mutex::new(()));
    let (ready, started) = mpsc::channel();
    let (release, retire) = mpsc::channel();
    let first = spawn_worker("failed-pass", generation.clone(), move || {
        ready.send(()).unwrap();
        retire.recv().unwrap();
        panic!("injected performance failure");
    })
    .unwrap();
    started.recv().unwrap();
    let replay = spawn_worker("fresh-pass", generation.clone(), || Ok(())).unwrap();
    assert!(!replay.is_finished());
    release.send(()).unwrap();
    assert!(first.join().is_err());
    replay.join().unwrap().unwrap();
    assert!(generation.try_lock().is_ok());
}

#[test]
fn queued_pause_cannot_be_consumed_after_a_reporting_fault() {
    let mut doc = blue_data::project::ProjectDocument::default();
    assert!(doc.load_xml(test_support::SINE, "score.blue", "queued").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    for transport in [false, true] {
        let (handle, pause) = pause_channel(1);
        let queue = live::Queue::default();
        let current = Mutex::default();
        let reporting = Reporting {
            pause: Some(&pause),
            current: &current,
            meters: None,
            log: &Log::default(),
            plan: &plan,
            queue: &queue,
        };
        handle.requests.send(OrdinaryPauseCommand::Pause).unwrap();
        reporting.check_health().unwrap();
        if transport {
            assert!(
                std::panic::catch_unwind(|| {
                    let _guard = pause.1.lock().unwrap();
                    panic!("injected pause failure");
                })
                .is_err()
            );
        } else {
            queue.fail();
        }
        assert!(reporting.next_pause(&pause.0).is_err());
        assert!(queue.check().is_err());
        assert_eq!(pause.0.try_recv().unwrap(), OrdinaryPauseCommand::Pause);
    }
}
