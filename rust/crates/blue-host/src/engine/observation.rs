//! Qualify ordinary playback independently of optional, lossy PUB traffic.
use super::{EngineError, EngineState, Lifecycle, MeterWindow, StopReason};
use serde_json::Value;

/// Parse the shared `"1:{outputs}:{keys}"` meter manifest under the same
/// limits for the ordinary window reader and the shared-session meters.
/// Returns the output count and the keys in request order.
pub(super) fn meter_manifest(manifest: &str) -> Result<(usize, Vec<String>), EngineError> {
    let bad = || EngineError::InvalidInput("Invalid project meter request".into());
    let (outputs, keys) = manifest
        .strip_prefix("1:")
        .and_then(|s| s.split_once(':'))
        .ok_or_else(bad)?;
    let outputs = outputs
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=256).contains(n))
        .ok_or_else(bad)?;
    let mut seen = std::collections::HashSet::new();
    let mut request = Vec::new();
    for key in keys.split(',') {
        if key.is_empty()
            || key.len() > 42
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || !seen.insert(key)
            || seen.len() > 256
            || seen.len() * outputs > 4096
        {
            return Err(bad());
        }
        request.push(key.to_owned());
    }
    Ok((outputs, request))
}

#[derive(Clone, Default)]
pub(super) struct Observations {
    active: bool,
    native_pass: Option<u64>,
    frames: u64,
    rate: Option<f64>,
    ksmps: Option<u32>,
    stopped: bool,
    lanes: usize,
    acknowledged: u64,
}

impl Observations {
    pub(super) fn project(caps: &Value, manifest: Option<&str>) -> Result<Self, EngineError> {
        let features = caps["features"]
            .as_array()
            .ok_or(EngineError::Protocol("invalid feature list"))?;
        for (needed, key) in [
            (true, "ordinary-terminal-v1"),
            (manifest.is_some(), "ordinary-meter-windows-v1"),
        ] {
            if needed && !features.iter().any(|f| f == key) {
                return Err(EngineError::UnsupportedCapability(key));
            }
        }
        let lanes = match manifest {
            None => 0,
            Some(manifest) => {
                let (outputs, keys) = meter_manifest(manifest)?;
                keys.len() * outputs
            }
        };
        Ok(Self {
            active: true,
            lanes,
            ..Self::default()
        })
    }

    /// Reject stale and replaced passes before exposing a recoverable error.
    pub(super) fn poll(
        &mut self,
        report: super::protocol::StateReport,
        sequence: &mut u64,
    ) -> Result<EngineState, EngineError> {
        let state = report.state;
        if state.sequence < *sequence {
            return Err(EngineError::Protocol("stale lifecycle sequence"));
        }
        // Frame updates can share a lifecycle sequence. A counted failure
        // must end a progressing pass in a new lifecycle transition.
        if report.failed_by_count.is_some()
            && (state.sequence == *sequence || state.sample_frames == 0)
        {
            return Err(EngineError::Protocol("invalid counted pass completion"));
        }
        self.observe(&state)?;
        *sequence = state.sequence;
        if state.stop_reason == StopReason::Error {
            return Err(match report.failed_by_count {
                Some(count) => EngineError::CsoundErrors {
                    count,
                    message: state.last_error,
                },
                None => EngineError::Performance(state.last_error),
            });
        }
        Ok(state)
    }

    pub(super) fn observe(&mut self, state: &EngineState) -> Result<(), EngineError> {
        if !self.active {
            return Ok(());
        }
        let error = EngineError::Protocol("invalid project pass observation");
        let stopped = state.lifecycle == Lifecycle::Stopped;
        if !state.engine_created
            || (!stopped && state.lifecycle != Lifecycle::Running)
            || state.running == stopped
            || self.stopped && !stopped
            || state.sample_frames < self.frames
            || state.sample_rate <= 0.
            || state.ksmps == 0
            || self.rate.is_some_and(|v| v != state.sample_rate)
            || self.ksmps.is_some_and(|v| v != state.ksmps)
            || state
                .pass_id
                .is_none_or(|id| id == 0 || self.native_pass.is_some_and(|p| p != id))
            || (state.stop_reason == StopReason::Completed && state.csound_errors != Some(0))
            || stopped != state.csound_errors.is_some()
            || stopped == (state.stop_reason == StopReason::None)
        {
            return Err(error);
        }
        self.native_pass = state.pass_id;
        self.frames = state.sample_frames;
        self.rate = Some(state.sample_rate);
        self.ksmps = Some(state.ksmps);
        self.stopped = stopped;
        Ok(())
    }

    pub(super) fn performing(&self, native_pass: u64) -> bool {
        self.active && !self.stopped && self.frames > 0 && self.native_pass == Some(native_pass)
    }

    pub(super) fn disable_meters(&mut self) {
        self.lanes = 0;
    }

    pub(super) fn meter_request(&self) -> Option<[u8; 16]> {
        if self.lanes == 0 {
            return None;
        }
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&self.native_pass?.to_le_bytes());
        bytes[8..].copy_from_slice(&self.acknowledged.to_le_bytes());
        Some(bytes)
    }

    pub(super) fn meter_reply(
        &mut self,
        payload: &[u8],
    ) -> Result<Option<MeterWindow>, EngineError> {
        let bad = || EngineError::Protocol("invalid ordinary meter window");
        let (head, data) = payload.split_at_checked(16).ok_or_else(bad)?;
        let pass = u64::from_le_bytes(head[..8].try_into().map_err(|_| bad())?);
        let sequence = u64::from_le_bytes(head[8..].try_into().map_err(|_| bad())?);
        if Some(pass) != self.native_pass || self.lanes == 0 {
            return Err(bad());
        }
        if sequence == 0 && data.is_empty() {
            return Ok(None);
        }
        if sequence <= self.acknowledged || data.len() != 12 * self.lanes {
            return Err(bad());
        }
        let mut lanes = Vec::with_capacity(self.lanes);
        for row in data.chunks_exact(12) {
            let mut lane = [0f32; 3];
            for (out, b) in lane.iter_mut().zip(row.chunks_exact(4)) {
                *out = f32::from_le_bytes(b.try_into().map_err(|_| bad())?);
                if !out.is_finite() || *out < 0. {
                    return Err(bad());
                }
            }
            if lane[2] < lane[1] {
                return Err(bad());
            }
            lanes.push(lane);
        }
        self.acknowledged = sequence;
        Ok(Some(MeterWindow { sequence, lanes }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn capabilities() -> Value {
        json!({"features":["ordinary-terminal-v1","ordinary-meter-windows-v1"]})
    }
    fn running() -> EngineState {
        EngineState {
            lifecycle: Lifecycle::Running,
            stop_reason: StopReason::None,
            engine_created: true,
            running: true,
            sample_rate: 44100.,
            ksmps: 64,
            sample_frames: 0,
            sequence: 1,
            last_error: String::new(),
            pass_id: Some(37),
            csound_errors: None,
            meters: None,
            dynamic_meters: None,
            meters_unavailable: false,
            output: Vec::new(),
        }
    }
    #[test]
    fn counted_completion_is_typed_and_bound_to_the_observed_pass() {
        let mut state = json!({
            "state":"stopped", "stopReason":"error", "running":false, "engineCreated":true,
            "sampleRate":44100, "ksmps":64, "sampleFrames":256, "sequence":38, "passId":37,
            "failureReason":"csound-errors", "csoundErrors":2, "lastError":"Two notes failed"
        });
        let poll = |snapshot: &Value| {
            let mut tracker = Observations::project(&capabilities(), None).unwrap();
            tracker.observe(&running()).unwrap();
            super::super::protocol::state_report(&serde_json::to_vec(snapshot).unwrap())
                .and_then(|report| tracker.poll(report, &mut 37))
                .unwrap_err()
        };
        assert!(
            matches!(poll(&state), EngineError::CsoundErrors { count: 2, message }
            if message == "Two notes failed")
        );
        for (key, value) in [
            ("sequence", json!(36)),
            ("sequence", json!(37)),
            ("sampleFrames", json!(0)),
            ("passId", json!(38)),
            ("passId", json!(0)),
            ("csoundErrors", json!(0)),
            ("csoundErrors", Value::Null),
            ("stopReason", json!("completed")),
            ("state", json!("running")),
        ] {
            let mut invalid = state.clone();
            invalid[key] = value;
            assert!(
                matches!(poll(&invalid), EngineError::Protocol(_)),
                "{invalid}"
            );
        }
        state["lastError"] = json!("Csound reported 2 performance error(s)");
        for reason in [json!("other"), json!("unknown"), Value::Null] {
            state["failureReason"] = reason;
            assert!(matches!(poll(&state), EngineError::Performance(_)));
        }
        state.as_object_mut().unwrap().remove("failureReason");
        assert!(matches!(
            poll(&state),
            EngineError::CsoundErrors { count: 2, .. }
        ));
        for (key, value) in [("sequence", 36), ("sequence", 37), ("sampleFrames", 0)] {
            let mut invalid = state.clone();
            invalid[key] = json!(value);
            assert!(matches!(poll(&invalid), EngineError::Protocol(_)));
        }
        for message in [
            "Csound reported 3 performance error(s)",
            "unrelated performance error(s)",
        ] {
            state["lastError"] = json!(message);
            assert!(matches!(poll(&state), EngineError::Performance(_)));
        }
    }

    #[test]
    fn equal_sequence_can_advance_but_the_same_pass_cannot_regress() {
        let mut tracker = Observations::project(&capabilities(), None).unwrap();
        let mut state = running();
        let mut sequence = 0;
        let mut poll = |tracker: &mut Observations, state| {
            tracker
                .poll(
                    super::super::protocol::StateReport {
                        state,
                        failed_by_count: None,
                    },
                    &mut sequence,
                )
                .unwrap()
        };
        state = poll(&mut tracker, state);
        assert!(!tracker.performing(37));
        state.sample_frames = 128;
        state = poll(&mut tracker, state);
        assert!(tracker.performing(37));
        assert!(!tracker.performing(38));
        state.sample_frames = 64;
        assert!(tracker.observe(&state).is_err());
        state.sample_frames = 256;
        state.pass_id = Some(38);
        assert!(tracker.observe(&state).is_err());
        state.pass_id = Some(37);
        state.running = false;
        state.lifecycle = Lifecycle::Stopped;
        state.stop_reason = StopReason::Completed;
        assert!(tracker.observe(&state).is_err());
        state.csound_errors = Some(1);
        assert!(tracker.observe(&state).is_err());
        state.csound_errors = Some(0);
        tracker.observe(&state).unwrap();
        assert!(!tracker.performing(37));
        assert!(tracker.observe(&running()).is_err());
    }
    #[test]
    fn acknowledge_only_a_complete_window_from_the_current_performance() {
        let mut tracker = Observations::project(&capabilities(), Some("1:1:Master")).unwrap();
        tracker.observe(&running()).unwrap();
        let request = tracker.meter_request().unwrap();
        let mut bytes = request.to_vec();
        assert!(tracker.meter_reply(&bytes).unwrap().is_none());
        bytes[8] = 5;
        bytes.extend_from_slice(&0.12f32.to_le_bytes());
        bytes.extend_from_slice(&0.25f32.to_le_bytes());
        assert!(tracker.meter_reply(&bytes).is_err());
        bytes.extend_from_slice(&1.3f32.to_le_bytes());
        bytes[0] = 36;
        assert!(tracker.meter_reply(&bytes).is_err());
        bytes[0] = 37;
        assert_eq!(tracker.meter_request().unwrap(), request);
        let window = tracker.meter_reply(&bytes).unwrap().unwrap();
        assert_eq!(window.lanes, [[0.12, 0.25, 1.3]]);
        assert_eq!(tracker.meter_request().unwrap()[8], 5);
        assert!(tracker.meter_reply(&bytes).is_err());
        bytes[8] = 6;
        bytes[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(tracker.meter_reply(&bytes).is_err());
    }
}
