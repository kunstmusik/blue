//! Observe a prepared Track pass. Native launch has confirmed the one Play.
use super::{Log, Observation, capture};
use blue_host::engine::{EngineSession, ScheduledTransport};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub(super) fn perform(
    mut session: EngineSession,
    revision: u32,
    cancelled: &AtomicBool,
    current: &Mutex<Observation>,
    log: &Log,
) -> Result<(), String> {
    let failed = |error| format!("Scheduled Track media failed. {error} Play again.");
    while !cancelled.load(Ordering::Acquire) {
        let snapshot = session
            .scheduled_state()
            .map_err(|error| failed(error.to_string()))?;
        if !snapshot.output.is_empty() {
            capture(snapshot.output.as_slice(), log.clone());
        }
        if snapshot.applied_revision != revision || snapshot.requested_revision != revision {
            return Err(failed("The active revision changed.".into()));
        }
        let frame = snapshot
            .frame
            .checked_sub(snapshot.origin_frame)
            .ok_or_else(|| failed("Invalid playback frame.".into()))?;
        current
            .lock()
            .map_err(|_| failed("Cannot publish playback position.".into()))?
            .elapsed = Some(frame as f64 / snapshot.sample_rate);
        match snapshot.transport {
            ScheduledTransport::Completed => {
                // The completed shared reader can leave Csound parked until
                // explicitly stopped. Its owned clock supplies completion.
                return session.stop().map_err(|error| failed(error.to_string()));
            }
            ScheduledTransport::Playing | ScheduledTransport::Draining => {}
            _ => return Err(failed("The transport is no longer playing.".into())),
        }
        thread::park_timeout(Duration::from_millis(16));
    }
    Ok(())
}
