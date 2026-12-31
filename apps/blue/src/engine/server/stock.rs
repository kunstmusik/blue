//! Observe one stock Score pass. The host owns the publication and Play proofs.
use super::{OrdinaryPauseCommand, Reporting, capture, finish_pause_state, set_pause_available};
use blue_host::engine::{EngineError, EngineSession, Lifecycle, ScheduledTransport, StopReason};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

pub(super) fn perform(
    mut session: EngineSession,
    revision: u32,
    cancelled: &AtomicBool,
    reporting: Reporting<'_>,
) -> Result<(), String> {
    let Reporting {
        pause,
        current,
        log,
        ..
    } = &reporting;
    let log = (*log).clone();
    let failed = |error| format!("Shared stock Score failed. {error} Play again.");
    if cancelled.load(Ordering::Acquire) {
        return Ok(());
    }
    reporting.check_health()?;
    let mut snapshot = session
        .play_stock()
        .map_err(|error| failed(error.to_string()))?;
    reporting.publish_meters(snapshot.meters.take(), snapshot.meters_unavailable);
    if let Some((_, published)) = pause
        && snapshot.transport == ScheduledTransport::Playing
    {
        set_pause_available(published, true);
    }
    let mut paused = false;
    let mut frozen_elapsed = None;
    loop {
        reporting.check_health()?;
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        if !snapshot.output.is_empty() {
            capture(snapshot.output.as_slice(), log.clone());
        }
        reporting.publish_meters(snapshot.meters.take(), snapshot.meters_unavailable);
        if snapshot.applied_revision != revision || snapshot.requested_revision != revision {
            return Err(failed("The active revision changed.".into()));
        }
        if !paused {
            let frame = snapshot
                .frame
                .checked_sub(snapshot.origin_frame)
                .ok_or_else(|| failed("Invalid playback frame.".into()))?;
            let elapsed = frame as f64 / snapshot.sample_rate;
            frozen_elapsed = Some(elapsed);
            current
                .lock()
                .map_err(|_| failed("Cannot publish playback position.".into()))?
                .elapsed = Some(elapsed);
        } else if let Some(elapsed) = frozen_elapsed {
            current
                .lock()
                .map_err(|_| failed("Cannot publish playback position.".into()))?
                .elapsed = Some(elapsed);
        }
        match snapshot.transport {
            ScheduledTransport::Completed => {
                if let Some((_, published)) = pause {
                    set_pause_available(published, false);
                }
                // The shared clock completes before the generic engine
                // publishes its final Csound error count and frame total.
                let terminal = session
                    .wait_for_completion(Duration::from_secs(5))
                    .map_err(|error| failed(error.to_string()))?;
                if !terminal.output.is_empty() {
                    capture(terminal.output.as_slice(), log.clone());
                }
                if !confirmed_end(
                    &terminal,
                    snapshot.frame,
                    snapshot.sample_rate,
                    snapshot.ksmps,
                ) {
                    return Err(failed(format!(
                        "Incomplete performance ({:?}, {:?} Csound errors, {} frames). {}",
                        terminal.stop_reason,
                        terminal.csound_errors,
                        terminal.sample_frames,
                        terminal.last_error
                    )));
                }
                return session.stop().map_err(|error| failed(error.to_string()));
            }
            ScheduledTransport::Playing if !paused => {}
            ScheduledTransport::Paused if paused => {}
            _ => return Err(failed("The transport is no longer playing.".into())),
        }
        if let Some((rx, published)) = pause {
            match reporting.next_pause(rx)? {
                Some(OrdinaryPauseCommand::Pause) if !paused => match session.pause_stock() {
                    Ok(next) => {
                        paused = next.transport == ScheduledTransport::Paused;
                        snapshot = next;
                        finish_pause_state(published, paused);
                        continue;
                    }
                    Err(EngineError::InvalidInput(msg)) => {
                        finish_pause_state(published, paused);
                        capture(format!("{msg}\n").as_bytes(), log.clone());
                    }
                    Err(error) => return Err(failed(error.to_string())),
                },
                Some(OrdinaryPauseCommand::Resume) if paused => match session.resume_stock() {
                    Ok(next) => {
                        paused = next.transport == ScheduledTransport::Paused;
                        snapshot = next;
                        finish_pause_state(published, paused);
                        continue;
                    }
                    Err(EngineError::InvalidInput(msg)) => {
                        finish_pause_state(published, paused);
                        capture(format!("{msg}\n").as_bytes(), log.clone());
                    }
                    Err(error) => return Err(failed(error.to_string())),
                },
                Some(_) => finish_pause_state(published, paused),
                None => {}
            }
        }
        thread::park_timeout(Duration::from_millis(16));
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        snapshot = session
            .stock_state()
            .map_err(|error| failed(error.to_string()))?;
    }
}

fn confirmed_end(
    terminal: &blue_host::engine::EngineState,
    frames: u64,
    rate: f64,
    quantum: u32,
) -> bool {
    terminal.lifecycle == Lifecycle::Stopped
        && !terminal.running
        && terminal.stop_reason == StopReason::Completed
        && terminal.csound_errors == Some(0)
        && frames > 0
        && terminal.sample_frames == frames
        && (terminal.sample_rate == 0. || terminal.sample_rate == rate)
        && (terminal.ksmps == 0 || terminal.ksmps == quantum)
}

#[test]
fn stock_completion_requires_matching_rendered_frames_and_layout() {
    let terminal = blue_host::engine::EngineState {
        lifecycle: Lifecycle::Stopped,
        stop_reason: StopReason::Completed,
        engine_created: true,
        running: false,
        sample_frames: 48000,
        sample_rate: 48000.,
        ksmps: 64,
        sequence: 2,
        last_error: String::new(),
        pass_id: Some(1),
        csound_errors: Some(0),
        meters: None,
        meters_unavailable: false,
        dynamic_meters: None,
        output: Vec::new(),
    };
    assert!(confirmed_end(&terminal, 48000, 48000., 64));
    assert!(!confirmed_end(&terminal, 48001, 48000., 64));
    assert!(!confirmed_end(&terminal, 48000, 44100., 64));
    assert!(!confirmed_end(&terminal, 48000, 48000., 32));
}
