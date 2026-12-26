//! One initial managed Play. No request has reached the private child yet.
//! An explicit restart resumes this same worker, never the caller's compilation.
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupFailure {
    Configuration,
    Transport,
    Launch,
    Exited,
    EndpointTimeout,
}

#[derive(Debug)]
pub struct StartupPrompt {
    pub failure: StartupFailure,
    pub automatic_attempted: bool,
    reply: SyncSender<()>,
}

impl StartupPrompt {
    /// A dropped, stale or disconnected prompt cannot authorize a restart.
    pub fn restart(self) {
        let _ = self.reply.try_send(());
    }
}

#[derive(Debug, Default)]
enum Stage {
    #[default]
    Initial,
    Automatic,
    Waiting(Option<StartupPrompt>),
    Restarting,
    AdmittingRetry,
    Recovered,
    Closed,
    Withdrawn,
}

/// Share only among the configurations for one user-initiated Play. Closing
/// this opportunity does not stop a healthy or already admitted performance.
#[derive(Debug, Default)]
pub struct StartupRecovery(Mutex<Stage>);

impl StartupRecovery {
    pub fn close(&self) {
        if let Ok(mut stage) = self.0.lock() {
            if matches!(*stage, Stage::Initial) {
                *stage = Stage::Closed;
            } else if !matches!(*stage, Stage::Closed) {
                *stage = Stage::Withdrawn;
            }
        }
    }

    /// An edit can withdraw a pending restart while the new endpoint is
    /// connecting. Ordinary first launches keep their existing edit handling.
    pub(super) fn admit(&self) -> bool {
        let Ok(mut stage) = self.0.lock() else {
            return false;
        };
        if matches!(*stage, Stage::Withdrawn) {
            return false;
        }
        if matches!(*stage, Stage::Automatic | Stage::Restarting) {
            *stage = Stage::AdmittingRetry;
        } else if !matches!(*stage, Stage::Recovered) {
            *stage = Stage::Closed;
        }
        true
    }

    pub(super) fn confirmed(&self) {
        if let Ok(mut stage) = self.0.lock()
            && matches!(*stage, Stage::AdmittingRetry)
        {
            *stage = Stage::Recovered;
        }
    }

    pub fn take_recovered(&self) -> bool {
        if let Ok(mut stage) = self.0.lock()
            && matches!(*stage, Stage::Recovered)
        {
            *stage = Stage::Closed;
            return true;
        }
        false
    }

    pub fn recovering(&self) -> bool {
        self.0.lock().is_ok_and(|stage| {
            matches!(
                *stage,
                Stage::Automatic | Stage::Waiting(_) | Stage::Restarting | Stage::AdmittingRetry
            )
        })
    }

    pub fn take_prompt(&self) -> Option<StartupPrompt> {
        match &mut *self.0.lock().ok()? {
            Stage::Waiting(prompt) => prompt.take(),
            _ => None,
        }
    }

    /// Only for pre-launch configuration or after confirmed child retirement.
    /// Never hold the state lock while waiting for UI. Stop remains bounded
    /// even if a native sheet outlives the document.
    pub fn retry(&self, failure: StartupFailure, cancelled: &AtomicBool) -> bool {
        if cancelled.load(Ordering::Acquire) {
            return false;
        }
        let answers = {
            let Ok(mut stage) = self.0.lock() else {
                return false;
            };
            match *stage {
                Stage::Initial if failure == StartupFailure::EndpointTimeout => {
                    *stage = Stage::Automatic;
                    return true;
                }
                Stage::Initial | Stage::Automatic => {}
                _ => return false,
            }
            let (reply, answers) = mpsc::sync_channel(1);
            *stage = Stage::Waiting(Some(StartupPrompt {
                failure,
                automatic_attempted: matches!(*stage, Stage::Automatic),
                reply,
            }));
            answers
        };
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            let answer = answers.recv_timeout(Duration::from_millis(40));
            let Ok(mut stage) = self.0.lock() else {
                return false;
            };
            if !matches!(*stage, Stage::Waiting(_)) {
                return false;
            }
            if Instant::now() < until && !cancelled.load(Ordering::Acquire) {
                match answer {
                    Ok(()) => {
                        *stage = Stage::Restarting;
                        return true;
                    }
                    Err(RecvTimeoutError::Timeout) => continue,
                    _ => {}
                }
            }
            *stage = Stage::Closed;
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread};

    #[test]
    fn startup_recovery_keeps_a_single_budget_and_rejects_stale_answers() {
        use StartupFailure::*;
        for failure in [Configuration, Launch, Transport, Exited, EndpointTimeout] {
            for action in ["restart", "cancel", "stop", "edit"] {
                let startup = Arc::new(StartupRecovery::default());
                let cancelled = AtomicBool::default();
                if failure == EndpointTimeout {
                    assert!(startup.retry(failure, &cancelled));
                    assert!(startup.recovering());
                }
                thread::scope(|scope| {
                    let worker = scope.spawn(|| startup.retry(failure, &cancelled));
                    let start = Instant::now();
                    let prompt = loop {
                        if let Some(prompt) = startup.take_prompt() {
                            break prompt;
                        }
                        assert!(start.elapsed() < Duration::from_secs(5));
                        thread::yield_now();
                    };
                    assert_eq!(prompt.failure, failure);
                    assert_eq!(prompt.automatic_attempted, failure == EndpointTimeout);
                    assert!(startup.take_prompt().is_none());
                    match action {
                        "stop" => cancelled.store(true, Ordering::Release),
                        "edit" => startup.close(),
                        _ => {}
                    }
                    if action == "cancel" {
                        drop(prompt);
                    } else {
                        prompt.restart();
                    }
                    assert_eq!(worker.join().unwrap(), action == "restart");
                    assert!(!startup.retry(EndpointTimeout, &cancelled));
                    assert!(startup.take_prompt().is_none());
                });
            }
        }
    }

    #[test]
    fn startup_recovery_closes_before_admission_and_rejects_an_edited_retry() {
        let startup = StartupRecovery::default();
        assert!(startup.admit());
        assert!(!startup.retry(StartupFailure::EndpointTimeout, &AtomicBool::default()));
        let startup = StartupRecovery::default();
        assert!(startup.retry(StartupFailure::EndpointTimeout, &AtomicBool::default()));
        startup.close();
        assert!(!startup.admit());
    }
}
