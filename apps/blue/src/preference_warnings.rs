//! App-wide feedback for automatic saves. Writers never wait for a prompt or
//! send file names, preference values or raw errors to the foreground.
use gpui_kit::{App, Global, PromptLevel, Task, component::WindowExt};
use std::{
    collections::BTreeSet,
    future::poll_fn,
    sync::{Arc, Mutex},
    task::{Poll, Waker},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Preference {
    Zoom,
    RecentProjects,
    Windows,
    Project,
    Preview,
    Source,
}

impl Preference {
    fn label(self) -> &'static str {
        match self {
            Self::Zoom => "app zoom",
            Self::RecentProjects => "recent projects",
            Self::Windows => "window layout",
            Self::Project => "project panel layout",
            Self::Preview => "preview panel layout",
            Self::Source => "source panel layout",
        }
    }
}

#[derive(Default)]
struct State {
    // At most one warning per destination until a successful write. A later
    // success re-arms the warning even if the first prompt is still open.
    failed: BTreeSet<Preference>,
    pending: BTreeSet<Preference>,
    listener: Option<Waker>,
}

#[derive(Default, Clone)]
pub(crate) struct Reporter(Arc<Mutex<State>>);

struct Warnings {
    reporter: Reporter,
    _listener: Task<()>,
}
impl Global for Warnings {}

impl Reporter {
    pub(crate) fn get(cx: &App) -> Self {
        cx.try_global::<Warnings>()
            .map(|w| w.reporter.clone())
            .unwrap_or_default()
    }

    pub(crate) fn published(&self, preference: Preference, saved: bool) {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if saved {
            state.failed.remove(&preference);
            // Recents merge operations, so a subsequent success may not
            // include the dropped record. Other writers replace a snapshot.
            if preference != Preference::RecentProjects {
                state.pending.remove(&preference);
            }
        } else if state.failed.insert(preference) {
            state.pending.insert(preference);
            let listener = state.listener.take();
            drop(state);
            // The last window can close before the foreground listener runs.
            // Recents already log once on the worker during shutdown.
            if preference != Preference::RecentProjects {
                eprintln!("Blue could not save {}.", preference.label());
            }
            if let Some(listener) = listener {
                listener.wake();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn failed(&self, preference: Preference) -> bool {
        self.0.lock().unwrap().failed.contains(&preference)
    }

    async fn wait_for_warning(&self) {
        poll_fn(|cx| {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if state.pending.is_empty() {
                state.listener = Some(cx.waker().clone());
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }

    // Only consume keys once a window can actually present the warning.
    pub(crate) fn take_message(&self) -> Option<String> {
        let mut pending = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut state.pending)
        };
        if pending.is_empty() {
            return None;
        }
        let mut message = String::new();
        if pending.remove(&Preference::RecentProjects) {
            message.push_str("An earlier update to recent projects could not be saved. ");
        }
        let repeat = !pending.is_empty();
        if repeat {
            let labels = pending
                .into_iter()
                .map(Preference::label)
                .collect::<Vec<_>>()
                .join(", ");
            message.push_str(&format!("Blue could not save a change to {labels}. "));
        }
        message.push_str("Check available disk space and write access to the Blue settings folder");
        if repeat {
            message.push_str(", then repeat the change");
        }
        message.push('.');
        Some(message)
    }
}

// Worker tests flush real OS threads. They consume the warnings on the
// test thread because GPUI's simulated scheduler disallows foreign wakeups.
// The separate UI tests drive the real listener on that scheduler.
#[cfg(test)]
pub(crate) fn record_only(cx: &mut App) -> Reporter {
    let reporter = Reporter::default();
    cx.set_global(Warnings {
        reporter: reporter.clone(),
        _listener: Task::ready(()),
    });
    reporter
}

pub(crate) fn install(cx: &mut App) {
    let reporter = Reporter::default();
    let receiver = reporter.clone();
    let listener = cx.spawn(async move |cx| {
        loop {
            receiver.wait_for_warning().await;
            let prompt = cx.update(|cx| {
                let handle = cx
                    .active_window()
                    .or_else(|| cx.windows().last().copied())?;
                handle
                    .update(cx, |root, window, cx| {
                        if window.has_active_prompt()
                            || (root.downcast::<gpui_kit::component::Root>().is_ok()
                                && window.has_active_dialog(cx))
                        {
                            return None;
                        }
                        let message = receiver.take_message()?;
                        Some(window.prompt(
                            PromptLevel::Warning,
                            "Blue preferences",
                            Some(&message),
                            &["OK"],
                            cx,
                        ))
                    })
                    .ok()
                    .flatten()
            });
            if let Some(prompt) = prompt {
                let _ = prompt.await;
                continue;
            }
            // Recheck pending keys after waiting for a window or dialog.
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
        }
    });
    cx.set_global(Warnings {
        reporter,
        _listener: listener,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn successful_snapshot_before_poll_clears_only_its_warning(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        cx.add_empty_window();
        cx.update(install);
        let reporter = cx.read(Reporter::get);
        for key in [Preference::Zoom, Preference::RecentProjects] {
            reporter.published(key, false);
            reporter.published(key, true);
        }
        cx.run_until_parked();
        let (_, message) = cx.pending_prompt().unwrap();
        assert!(message.contains("earlier update to recent projects"));
        assert!(!message.contains("app zoom"));
        assert!(!message.contains("repeat the change"));
        cx.simulate_prompt_answer("OK");
    }

    #[gpui::test]
    fn a_failed_preference_write_waits_for_the_close_prompt(cx: &mut TestAppContext) {
        let (_dir, _shell, mut view) =
            crate::test_support::open_score(cx, crate::test_support::SINE, true);
        cx.update(crate::prompt::install);
        cx.update(install);
        let mut answer = view.update(|window, cx| {
            window.prompt(
                PromptLevel::Warning,
                "Save changes before proceeding?",
                None,
                &["Cancel", "Don't Save", "Save"],
                cx,
            )
        });
        let reporter = cx.read(Reporter::get);
        reporter.published(Preference::Windows, false);
        cx.run_until_parked();
        assert_eq!(answer.try_recv().unwrap(), None);
        view.simulate_keystrokes("escape");
        view.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("escape").unwrap(),
        });
        cx.run_until_parked();
        assert_eq!(answer.try_recv().unwrap(), Some(0));
        assert!(!view.update(|window, _| window.has_active_prompt()));
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(view.update(|window, _| window.has_active_prompt()));
        view.simulate_keystrokes("enter");
        view.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
    }

    #[gpui::test]
    fn successful_snapshot_while_a_dialog_is_open_cancels_the_warning(cx: &mut TestAppContext) {
        let (_dir, _shell, mut view) =
            crate::test_support::open_score(cx, crate::test_support::SINE, true);
        cx.update(install);
        view.update(|window, cx| window.open_dialog(cx, |dialog, _, _| dialog.title("Working")));
        let reporter = cx.read(Reporter::get);
        reporter.published(Preference::Windows, false);
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        reporter.published(Preference::Windows, true);
        view.update(|window, cx| window.close_dialog(cx));
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        reporter.published(Preference::Windows, false);
        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("OK");
    }
}
