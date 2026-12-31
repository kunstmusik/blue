//! Observe a prepared Track pass. Native launch has confirmed the one Play.
use super::{OrdinaryPauseCommand, Reporting, capture, finish_pause_state, set_pause_available};
use blue_host::engine::{EngineError, EngineSession, ScheduledTransport};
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
    let failed = |error| format!("Scheduled Track media failed. {error} Play again.");
    let mut paused = false;
    let mut activated = false;
    let mut delivery = crate::engine::live::Delivery::default();
    while !cancelled.load(Ordering::Acquire) {
        reporting.check_health()?;
        if let Some((rx, published)) = pause {
            match reporting.next_pause(rx)? {
                Some(OrdinaryPauseCommand::Pause) if !paused => match session.pause_track_media() {
                    Ok(next) => {
                        if !next.output.is_empty() {
                            capture(next.output.as_slice(), log.clone());
                        }
                        reporting.publish_meters(next.meters, next.meters_unavailable);
                        paused = next.transport == ScheduledTransport::Paused;
                        finish_pause_state(published, paused);
                        if next.transport == ScheduledTransport::Completed {
                            set_pause_available(published, false);
                        }
                    }
                    Err(EngineError::InvalidInput(msg))
                    | Err(EngineError::Rejected { message: msg, .. }) => {
                        finish_pause_state(published, paused);
                        capture(format!("{msg}\n").as_bytes(), log.clone());
                    }
                    Err(error) => return Err(failed(error.to_string())),
                },
                Some(OrdinaryPauseCommand::Resume) if paused => {
                    match session.resume_track_media() {
                        Ok(next) => {
                            if !next.output.is_empty() {
                                capture(next.output.as_slice(), log.clone());
                            }
                            reporting.publish_meters(next.meters, next.meters_unavailable);
                            paused = next.transport == ScheduledTransport::Paused;
                            finish_pause_state(published, paused);
                            if next.transport == ScheduledTransport::Completed {
                                set_pause_available(published, false);
                            }
                        }
                        Err(EngineError::InvalidInput(msg))
                        | Err(EngineError::Rejected { message: msg, .. }) => {
                            finish_pause_state(published, paused);
                            capture(format!("{msg}\n").as_bytes(), log.clone());
                        }
                        Err(error) => return Err(failed(error.to_string())),
                    }
                }
                Some(_) => finish_pause_state(published, paused),
                None => {}
            }
        }
        let mut snapshot = session
            .scheduled_state()
            .map_err(|error| failed(error.to_string()))?;
        if !snapshot.output.is_empty() {
            capture(snapshot.output.as_slice(), log.clone());
        }
        reporting.publish_meters(snapshot.meters.take(), snapshot.meters_unavailable);
        if snapshot.applied_revision != revision || snapshot.requested_revision != revision {
            return Err(failed("The active revision changed.".into()));
        }
        // `unix/track_media.rs` reports pause-adjusted `origin_frame` and frozen `frame` while paused.
        let active_frame = snapshot
            .frame
            .checked_sub(snapshot.origin_frame)
            .ok_or_else(|| failed("Invalid playback frame.".into()))?;
        current
            .lock()
            .map_err(|_| failed("Cannot publish playback position.".into()))?
            .elapsed = Some(active_frame as f64 / snapshot.sample_rate);
        match snapshot.transport {
            ScheduledTransport::Completed if !paused => {
                if let Some((_, published)) = pause {
                    set_pause_available(published, false);
                }
                reporting.queue.finish_pass()?;
                // The completed shared reader can leave Csound parked until
                // explicitly stopped. Its owned clock supplies completion.
                return session.stop().map_err(|error| failed(error.to_string()));
            }
            ScheduledTransport::Playing | ScheduledTransport::Draining if !paused => {
                if !activated {
                    activated = true;
                    if let Some((_, published)) = pause {
                        set_pause_available(published, true);
                    }
                }
            }
            ScheduledTransport::Paused if paused => {}
            _ => return Err(failed("The transport is no longer playing.".into())),
        }
        reporting.flush_edits(&mut delivery, &mut session)?;
        thread::park_timeout(Duration::from_millis(16));
    }
    Ok(())
}
