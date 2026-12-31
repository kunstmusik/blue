//! Isolate the two executor drains ahead of Cancel in click_transport.
//! Always locate the button on the current rendered frame at click time.
use super::{
    DiskTrial, Instant, Job, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext,
    VisualTestContext, check_cancel, disk_trials, gpui,
};
use gpui_kit::{App, InputEvent as _, Window};

#[derive(Clone, Copy)]
pub(super) enum Delivery {
    Both,
    Before,
    Between,
    Neither,
    Batched,
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7"]
fn desktop_exchange_cancel_both_64(cx: &mut TestAppContext) {
    disk_trials(cx, DiskTrial::Dispatch(Delivery::Both))
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7"]
fn desktop_exchange_cancel_before_64(cx: &mut TestAppContext) {
    disk_trials(cx, DiskTrial::Dispatch(Delivery::Before))
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7"]
fn desktop_exchange_cancel_between_64(cx: &mut TestAppContext) {
    disk_trials(cx, DiskTrial::Dispatch(Delivery::Between))
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7"]
fn desktop_exchange_cancel_neither_64(cx: &mut TestAppContext) {
    disk_trials(cx, DiskTrial::Dispatch(Delivery::Neither))
}

#[gpui::test]
#[ignore = "opt-in desktop timing with BLUE_ENGINE_PATH and Csound 7"]
fn desktop_exchange_cancel_batched_64(cx: &mut TestAppContext) {
    disk_trials(cx, DiskTrial::Dispatch(Delivery::Batched))
}

pub(super) struct Stages {
    lookup_start: Instant,
    lookup_end: Instant,
    down_start: Instant,
    down_end: Instant,
    pub(super) up_start: Instant,
    up_end: Instant,
}

impl Stages {
    pub(super) fn report(self, origin: Instant, phase: &str, pair: usize) {
        let [lookup, located, down, pressed, up, released] = [
            self.lookup_start,
            self.lookup_end,
            self.down_start,
            self.down_end,
            self.up_start,
            self.up_end,
        ]
        .map(|at| at.duration_since(origin).as_micros());
        eprintln!(
            "exchange-dispatch,{phase},{pair},{lookup},{located},{down},{pressed},{up},{released}"
        );
    }
}

impl Delivery {
    pub(super) fn kind(self) -> &'static str {
        match self {
            Self::Both => "both64",
            Self::Before => "before64",
            Self::Between => "between64",
            Self::Neither => "neither64",
            Self::Batched => "batched64",
        }
    }

    pub(super) fn click(self, view: &mut VisualTestContext, job: &Job) -> Stages {
        if matches!(self, Self::Both | Self::Before) {
            view.run_until_parked();
        }
        let lookup_start = Instant::now();
        let position = view
            .debug_bounds("offline-dismiss")
            .expect("rendered Cancel")
            .center();
        let lookup_end = Instant::now();

        let press = |window: &mut Window, cx: &mut App| {
            window.dispatch_event(
                MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        };
        let release = |window: &mut Window, cx: &mut App| {
            window.dispatch_event(
                MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        };
        let before_release = || {
            assert!(
                job.cancel_requested.get().is_none(),
                "Cancel before release"
            );
            Instant::now()
        };

        // In the four controls each event owns a window update, as in GPUI
        // 0.3.0 simulate_click. Batch only the immediate gesture to defer
        // the cost of completing that update until after the release.
        let down_start = Instant::now();
        let (down_end, up_start) = if matches!(self, Self::Batched) {
            view.update(|window, cx| {
                press(window, cx);
                let down_end = Instant::now();
                let up_start = before_release();
                release(window, cx);
                (down_end, up_start)
            })
        } else {
            view.update(press);
            let down_end = Instant::now();
            if matches!(self, Self::Both | Self::Between) {
                view.run_until_parked();
            }
            let up_start = before_release();
            view.update(release);
            (down_end, up_start)
        };
        let up_end = Instant::now();
        view.run_until_parked(); // simulate_event after release
        view.run_until_parked(); // click_transport after simulate_click
        let requested = *job
            .cancel_requested
            .get()
            .expect("Cancel was not dispatched");
        assert!((up_start..=up_end).contains(&requested));
        Stages {
            lookup_start,
            lookup_end,
            down_start,
            down_end,
            up_start,
            up_end,
        }
    }
}

#[gpui::test]
fn live_lookup_cancel_on_release_with_both_drains(cx: &mut TestAppContext) {
    check_cancel(cx, |view, job| {
        Delivery::Both.click(view, job);
    });
}

#[gpui::test]
fn live_lookup_cancel_on_release_with_before_drain(cx: &mut TestAppContext) {
    check_cancel(cx, |view, job| {
        Delivery::Before.click(view, job);
    });
}

#[gpui::test]
fn live_lookup_cancel_on_release_with_between_drain(cx: &mut TestAppContext) {
    check_cancel(cx, |view, job| {
        Delivery::Between.click(view, job);
    });
}

#[gpui::test]
fn live_lookup_cancel_on_release_without_drains(cx: &mut TestAppContext) {
    check_cancel(cx, |view, job| {
        Delivery::Neither.click(view, job);
    });
}

#[gpui::test]
fn live_lookup_cancel_on_release_in_one_update(cx: &mut TestAppContext) {
    check_cancel(cx, |view, job| {
        Delivery::Batched.click(view, job);
    });
}
