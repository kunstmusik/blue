//! The initial window batch owns startup. Only a terminal signal bypasses
//! normal interactive Quit. Service cleanup belongs to GPUI quit observers.
use crate::controls;
use gpui_kit::{AnyWindowHandle, App, Context, EntityId, Global};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    marker::PhantomData,
    rc::Rc,
};

pub(crate) mod focused_input;
#[cfg(unix)]
pub(super) mod signals;

// GPUI's Linux fallback can create successful but invisible windows.
#[cfg(any(target_os = "linux", test))]
pub(super) fn require_display(compositor: &str) -> Result<(), &'static str> {
    if compositor == "headless" {
        Err("Blue needs a graphical desktop. Connect to a Wayland or X11 display and try again.")
    } else {
        Ok(())
    }
}

pub(super) fn install(cx: &mut App) {
    cx.on_app_quit(controls::shutdown).detach();
    #[cfg(unix)]
    signals::observe(cx);
}

/// GPUI 0.3 can deliver an entity creation effect after it removed the
/// creating window in the same update. Its dispatcher unwraps the missing
/// window before invoking the callback. Retire creation hooks while those
/// effects drain. Subscriptions on existing views stay attached.
pub(crate) fn observe_new<T: 'static>(cx: &App, init: fn(&mut T, &mut Context<T>)) {
    let subscribe = move |cx: &App| cx.observe_new::<T>(move |view, _, cx| init(view, cx));
    let mut hook = Rc::new(Cell::new(Some(subscribe(cx))));
    cx.on_window_closed(move |cx, _| {
        // Closing another window in this batch supersedes the pending restart.
        hook.take();
        hook = Rc::default();
        let pending = Rc::downgrade(&hook);
        cx.defer(move |cx| {
            if let Some(hook) = pending.upgrade() {
                hook.set(Some(subscribe(cx)));
            }
        });
    })
    .detach();
}

struct Observed<Tag>(RefCell<HashSet<EntityId>>, PhantomData<fn() -> Tag>);

impl<Tag: 'static> Global for Observed<Tag> {}

pub(crate) fn is_observed<Tag: 'static>(entity: EntityId, cx: &App) -> bool {
    cx.try_global::<Observed<Tag>>()
        .is_some_and(|observed| observed.0.borrow().contains(&entity))
}

/// Only one of creation and focus recovery may install a given entity hook.
pub(crate) fn begin_observing<Tag: 'static, T: 'static>(cx: &mut Context<T>) -> bool {
    if !cx.has_global::<Observed<Tag>>() {
        cx.set_global(Observed::<Tag>(RefCell::default(), PhantomData));
    }
    let entity = cx.entity_id();
    if !cx.global::<Observed<Tag>>().0.borrow_mut().insert(entity) {
        return false;
    }
    cx.on_release(move |_, cx| {
        if let Some(observed) = cx.try_global::<Observed<Tag>>() {
            observed.0.borrow_mut().remove(&entity);
        }
    })
    .detach();
    true
}

#[derive(Default)]
pub(super) struct Startup {
    opened: bool,
    controls_started: bool,
}

impl Startup {
    pub(super) fn observe(&mut self, result: gpui_kit::Result<AnyWindowHandle>, cx: &mut App) {
        match result {
            Ok(_) => self.opened = true,
            Err(error) => {
                crate::alert_active_or_log(&format!("Could not open project window. {error}"), cx)
            }
        }
        // A document can close during recovery, or another command can
        // independently open a window while an initial open is pending.
        if !self.controls_started && !cx.windows().is_empty() {
            self.controls_started = true;
            controls::start_saved(cx);
        }
    }

    pub(super) fn rollback_if_failed(self, cx: &mut App) -> bool {
        if !self.opened && cx.windows().is_empty() {
            // AppKit's normal termination exits successfully without returning
            // from run(). Drain the same bounded observers before failing.
            cx.shutdown();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::{Service, start, status};
    use gpui_kit::{self as gpui, AppContext as _, TestAppContext};

    #[test]
    fn linux_desktop_rejects_invisible_windows() {
        assert!(require_display("headless").is_err());
        assert!(require_display("Wayland").is_ok());
        assert!(require_display("X11").is_ok());
    }

    #[gpui::test]
    fn entity_hooks_are_registered_once_per_lifetime(cx: &mut TestAppContext) {
        struct One;
        struct Two;
        let entity = cx.new(|cx| {
            assert!(begin_observing::<One, _>(cx));
            assert!(!begin_observing::<One, _>(cx));
            assert!(begin_observing::<Two, _>(cx));
        });
        let id = entity.entity_id();
        cx.read(|cx| {
            assert!(is_observed::<One>(id, cx));
            assert!(is_observed::<Two>(id, cx));
        });
        drop(entity);
        cx.update(|cx| cx.defer(|_| {}));
        cx.read(|cx| {
            assert!(!is_observed::<One>(id, cx));
            assert!(!is_observed::<Two>(id, cx));
        });
    }

    fn failed() -> gpui::Result<AnyWindowHandle> {
        Err(std::io::Error::other("simulated native window failure").into())
    }

    #[gpui::test]
    fn no_window_unwinds_partial_services_and_refuses_late_start(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            cx.on_app_quit(controls::shutdown).detach();
            // Simulate a listener that started before another stage failed.
            start(Service::Osc, 0, cx);
            assert!(status(Service::Osc, cx).port.is_some());
            let mut batch = Startup::default();
            batch.observe(failed(), cx);
            batch.observe(failed(), cx);
            assert!(!batch.controls_started);
            assert!(batch.rollback_if_failed(cx));
            start(Service::Osc, 0, cx);
            start(Service::Mcp, 0, cx);
            assert!(status(Service::Osc, cx).port.is_none());
            assert!(!status(Service::Mcp, cx).loading);
        });
    }

    #[gpui::test]
    fn failure_on_either_side_of_a_good_window_preserves_it(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let mut batch = Startup::default();
        cx.update(|cx| batch.observe(failed(), cx));
        cx.update(|cx| crate::launch::present(vec![], cx));
        cx.run_until_parked();
        cx.update(|cx| {
            let handle = cx.windows()[0];
            let mut competing = Startup::default();
            competing.observe(failed(), cx);
            assert!(competing.controls_started);
            assert!(!competing.rollback_if_failed(cx));
            batch.observe(Ok(handle), cx);
            batch.observe(failed(), cx);
            assert!(!batch.rollback_if_failed(cx));
            assert_eq!(cx.windows(), [handle]);
        });
    }
}
