//! The Score worker may capture just the first reader on the confirmed dry rack.
//! An installed reader keeps its original private bytes across later edits.
use super::*;
use blue_host::{Options, PreparedMixerSample, prepare_mixer_sample};

pub(super) fn request<'a>(
    candidate: &'a LiveMixerRoutingCandidate,
    state: &super::super::Desired,
) -> Option<(&'a str, u32)> {
    if candidate.gates_only()
        || candidate.retain_effect()
        || state.shared_routes.is_some()
        || !state.audible_rack.as_ref()?.processors.is_empty()
    {
        return None;
    }
    let [processor] = candidate.effect().processors.as_slice() else {
        return None;
    };
    processor.sample_request()
}

const GRANT: &str =
    "Mixer sample needs folder access. Undo and reopen the project with --audio-root.";
const SOURCE: &str = "Mixer sample unavailable. Undo the insert, fix the WAV and Redo.";

pub(super) fn correction(error: &DeliveryError) -> String {
    match error {
        DeliveryError::InvalidInput(reason) if reason == GRANT => GRANT.into(),
        DeliveryError::InvalidInput(reason) if reason == SOURCE => SOURCE.into(),
        _ => "Mixer sample stayed dry. Undo the insert and check Score playback.".into(),
    }
}

impl Queue {
    // A selector edit can arrive as Compiled. Use the pending rack identity
    // so unrelated edits do not cancel a recording that won't be requeued.
    pub(in crate::engine::live) fn reader_replaced(&self, doc: &ProjectDocument) -> bool {
        let (layout, reader) = {
            let Ok(state) = self.desired() else {
                return true;
            };
            // During negotiation the folded document can become a real
            // queued request before commit finishes. Only the latest
            // snapshot can authorize a sample across that handoff.
            if state.awaiting_mixer && state.unadmitted.is_some() {
                return true;
            }
            if state.pending_inserts.upgrade().is_none()
                && state.preparing_sample.upgrade().is_none()
            {
                return false;
            }
            let (Some(layout), Some(Ok(rack))) = (&state.routing, &state.rack_queued) else {
                return false;
            };
            let [reader] = rack.processors.as_slice() else {
                return false;
            };
            if reader.sample_request().is_none() {
                return false;
            }
            (layout.clone(), reader.clone())
        };
        !doc.live_mixer_routing_update(&layout).is_ok_and(|next| {
            !next.retain_effect()
                && next.effect().processors.as_slice() == std::slice::from_ref(&reader)
        })
    }

    pub(super) fn prepare_reader(
        &self,
        candidate: &LiveMixerRoutingCandidate,
        audio: Option<&Options>,
        desired: &AtomicU32,
        epoch: u64,
        layout: &Arc<LiveMixerRoutingStartup>,
    ) -> Result<Option<Arc<PreparedMixerSample>>, DeliveryError> {
        let reader = {
            let state = self.desired().map_err(delivery_failure)?;
            request(candidate, &state)
        };
        let Some((name, rate)) = reader else {
            return Ok(None);
        };
        let audio = audio.ok_or_else(|| DeliveryError::InvalidInput(GRANT.into()))?;
        let current = || {
            self.delivery_check()?;
            if audio.cancelled.load(Ordering::Acquire)
                || desired.load(Ordering::Acquire) != candidate.revision()
                || !self
                    .desired()
                    .map_err(delivery_failure)?
                    .owns_routing(epoch, layout)
            {
                return Err(DeliveryError::Fenced);
            }
            if audio.audio_revoked.load(Ordering::Acquire) {
                return Err(DeliveryError::InvalidInput(GRANT.into()));
            }
            Ok(())
        };
        current()?;
        // No queue guard survives either check. The host rechecks the grant,
        // desired revision and capture again at staging and adoption.
        let captured = prepare_mixer_sample(name, audio, rate);
        current()?;
        captured
            .map(|sample| Some(Arc::new(sample)))
            .map_err(|_| DeliveryError::InvalidInput(SOURCE.into()))
    }
}
