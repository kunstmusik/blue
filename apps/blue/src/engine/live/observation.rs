//! The visible editor owns the only strong token. The ordinary worker
//! samples one batch after control delivery, never holding the queue over I/O.
use super::{Player, Queue};
use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(50);

pub(crate) struct AutomatedSubscription {
    token: Arc<()>,
    owner: String,
    parameters: Vec<String>,
}

pub(super) struct Readback {
    token: Weak<()>,
    channels: Arc<[String]>,
    latest: Option<(Instant, Vec<Option<f64>>)>,
}

impl Player {
    /// Subscribe to the selected automated controls, returning only the
    /// latest confirmed sample in request order. Pass the opaque assignment
    /// key and authored parameter IDs, never the displayed instrument number
    /// or generated channel names. Drop the subscription on hide/detach.
    pub(crate) fn automated_values(
        &self,
        subscription: &mut Option<AutomatedSubscription>,
        document: &str,
        revision: u32,
        owner: &str,
        parameters: &[String],
    ) -> Option<Vec<Option<f64>>> {
        let previous = subscription.take();
        let live = self.live.as_ref()?;
        if !live.bindings_current
            || live.live_input
            || self.clips_active()
            || self.position.is_none()
            || live.plan.document != document
            || live.revision != revision
            || parameters.is_empty()
            || parameters.len() > 256
        {
            return None;
        }
        let mut desired = live.queue.desired().ok()?;
        if desired.epoch != live.epoch {
            return None;
        }
        if let Some(previous) = previous
            && previous.owner == owner
            && previous.parameters == parameters
            && let Some(active) = &desired.readback
            && active.token.ptr_eq(&Arc::downgrade(&previous.token))
        {
            *subscription = Some(previous);
            return active
                .latest
                .as_ref()
                .filter(|(at, _)| at.elapsed() <= INTERVAL * 5)
                .map(|(_, sample)| sample.clone());
        }

        let mut channels = Vec::with_capacity(parameters.len());
        for id in parameters {
            let control = live
                .plan
                .controls
                .iter()
                .find(|control| control.owner == owner && control.parameter_id == *id)?;
            if channels.contains(&control.channel) {
                return None;
            }
            channels.push(control.channel.clone());
        }
        let token = Arc::new(());
        desired.readback = Some(Readback {
            token: Arc::downgrade(&token),
            channels: channels.into(),
            latest: None,
        });
        *subscription = Some(AutomatedSubscription {
            token,
            owner: owner.to_owned(),
            parameters: parameters.to_vec(),
        });
        None
    }

    /// Inspect the single-channel host reply independently of UI refreshes.
    #[cfg(test)]
    pub(crate) fn test_channel_sample(&self) -> Option<(Instant, f64)> {
        let desired = self.live.as_ref()?.queue.lock();
        let (stamp, values) = desired.readback.as_ref()?.latest.as_ref()?;
        let [Some(value)] = values.as_slice() else {
            return None;
        };
        Some((*stamp, *value))
    }

    #[cfg(test)]
    pub(crate) fn test_automated_read(
        &self,
        read: impl FnOnce(&[String]) -> Option<Vec<Option<f64>>>,
    ) {
        let mut due = Instant::now();
        self.live.as_ref().unwrap().queue.observe_due(
            &mut due,
            Instant::now(),
            Some(1),
            |_, channels| read(channels),
        );
    }
}

impl Queue {
    /// Reconcile the display with the last receipt, never with a requested
    /// edit. No engine calls or UI dispatch while holding the queue.
    pub(in crate::engine) fn sync_meter_routes(
        &self,
        pass: &crate::engine::meter::MeterPass,
    ) -> Result<(), String> {
        let state = self.desired()?;
        if let Some(owners) = &state.gate_owners
            && !state.compiled_subchannels.is_empty()
        {
            pass.bind_compiled(owners, |id| state.compiled_subchannels.contains_key(id))?;
        }
        Ok(())
    }

    /// The deadline belongs to the worker, not a subscription. Rapid editor
    /// changes cannot create a backlog or reset the read rate. The host
    /// checks that each channel is exported and currently owned by a curve.
    pub(in crate::engine) fn observe_due(
        &self,
        due: &mut Instant,
        now: Instant,
        native_pass: Option<u64>,
        read: impl FnOnce(u64, &[String]) -> Option<Vec<Option<f64>>>,
    ) {
        let Some(pass) = native_pass else {
            if let Ok(mut desired) = self.desired() {
                desired.readback = None;
            }
            return;
        };
        if now < *due {
            return;
        }
        *due = now + INTERVAL;
        let (token, channels) = {
            let Ok(mut desired) = self.desired() else {
                return;
            };
            let Some(active) = &desired.readback else {
                return;
            };
            if active.token.strong_count() == 0 {
                desired.readback = None;
                return;
            }
            if !desired.pending.is_empty() {
                return;
            }
            (active.token.clone(), active.channels.clone())
        };
        let values = read(pass, &channels).filter(|values| {
            values.len() == channels.len() && values.iter().flatten().all(|v| v.is_finite())
        });
        if let Ok(mut desired) = self.desired()
            && let Some(active) = &mut desired.readback
            && token.ptr_eq(&active.token)
            && token.strong_count() != 0
        {
            active.latest = values.map(|sample| (now, sample));
        }
    }
}
