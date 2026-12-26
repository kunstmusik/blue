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
                                .publish(blue_host::engine::MeterWindow {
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
