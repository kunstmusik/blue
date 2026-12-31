//! Process-lifetime Unix bindings, installed only for the windowed desktop.
use gpui_kit::App;
use signal_hook_registry::{SigId, register, unregister};
use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

static REQUESTED: AtomicBool = AtomicBool::new(false);
const POLL: Duration = Duration::from_millis(200);
const GRACE: Duration = Duration::from_secs(5);

pub(crate) struct Registration {
    ids: Vec<SigId>,
    _alive: mpsc::Sender<()>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        for id in self.ids.drain(..) {
            unregister(id);
        }
    }
}

pub(crate) fn install() -> io::Result<Registration> {
    install_with_deadline(GRACE)
}

fn install_with_deadline(grace: Duration) -> io::Result<Registration> {
    let (alive, exit) = mpsc::channel();
    let mut guard = Registration {
        ids: Vec::new(),
        _alive: alive,
    };
    for signal in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: the callback only sets a static lock-free flag. No GPUI
        // access, allocation, locks, I/O, destructors or unwinding.
        let id = unsafe { register(signal, || REQUESTED.store(true, Ordering::Relaxed)) }?;
        guard.ids.push(id);
    }
    // Keep the deadline independent of the event loop and worker pool.
    thread::Builder::new()
        .name("blue-termination".into())
        .spawn(move || {
            while !REQUESTED.load(Ordering::Relaxed) {
                if exit.recv_timeout(POLL) != Err(mpsc::RecvTimeoutError::Timeout) {
                    return;
                }
            }
            if exit.recv_timeout(grace) == Err(mpsc::RecvTimeoutError::Timeout) {
                // SAFETY: normal shutdown stalled. Do not wait for any exit
                // handlers or destructors, which may themselves be blocked.
                unsafe { libc::_exit(1) }
            }
        })?;
    Ok(guard)
}

pub(super) fn observe(cx: &mut App) {
    cx.spawn(async move |cx| {
        while !REQUESTED.load(Ordering::Relaxed) {
            cx.background_executor().timer(POLL).await;
        }
        // Leave recovery files intact. Platform quit invokes the bounded
        // render cancellation, control shutdown and preference drains.
        cx.update(|cx| {
            #[cfg(target_os = "macos")]
            crate::macos::guard(None);
            cx.quit();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_signal_is_observed_in_a_disposable_child() {
        const CASE: &str = "BLUE_TEST_TERMINATION_SIGNAL";
        if let Ok(case) = std::env::var(CASE) {
            let signal = match case.as_str() {
                "int" => libc::SIGINT,
                "term" | "stalled" => libc::SIGTERM,
                _ => panic!("unexpected signal test"),
            };
            let _guard = if case == "stalled" {
                install_with_deadline(Duration::ZERO)
            } else {
                install()
            }
            .unwrap();
            assert!(!REQUESTED.load(Ordering::Relaxed));
            // SAFETY: raise targets this test thread only, after registration.
            assert_eq!(unsafe { libc::raise(signal) }, 0);
            assert!(REQUESTED.load(Ordering::Relaxed));
            if case == "stalled" {
                thread::sleep(GRACE);
                panic!("stalled child outlived the watchdog");
            }
            return;
        }
        for case in ["int", "term", "stalled"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "lifecycle::signals::tests::unix_signal_is_observed_in_a_disposable_child",
                ])
                .env(CASE, case)
                .output()
                .unwrap();
            if case == "stalled" {
                assert_eq!(result.status.code(), Some(1), "{result:?}");
                continue;
            }
            assert!(result.status.success(), "{result:?}");
            assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
        }
    }
}
