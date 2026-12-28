//! Protocol v2, based on the Blue Engine README and the native protocol tests.
use super::{
    Control, Curve, CurveKind, EngineError, EngineProgram, EngineState, Lifecycle, StopReason,
};
use blue_data::project::EngineControl;
use serde_json::Value;
use std::collections::HashSet;

pub(super) use super::MAX_REQUEST;
pub(super) const MAX_REPLY: usize = 64 * 1024;
pub(super) const MAX_EVENT: usize = 16 * 1024;
pub(super) const TOPIC: &[u8] = b"engine.state";
/// Advisory mixer meters: 256 layout strips plus 256 route slots, 64-byte
/// keys and `CsoundMaxAudioChannels` lanes per entry.
pub(super) const METERS_TOPIC: &[u8] = b"engine.meters";
pub(super) const MAX_METER_FRAME: usize = 8 + 512 * (64 + 256 * 16);
pub(super) const LAUNCH_QUERY: &[u8] = b"launch-name-v1";
pub(super) const BATCH: usize = 128;
pub(super) const MAX_AUTOMATIONS: usize = 256;
pub(super) const MAX_POINTS: usize = 65_536;
use super::MAX_CHANNELS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Request {
    Compile,
    Score,
    Option,
    Start,
    StartShared,
    SharedPublish,
    SharedControl,
    SharedRead,
    InputBatch,
    InputRelease,
    InputPanic,
    ProjectEvaluate,
    InputRead,
    SharedTransactionStage,
    SharedTransactionDecide,
    SharedTransactionRead,
    OrchestraStatus,
    OrchestraPrepare,
    OrchestraPublish,
    OrchestraCancel,
    OrchestraInspect,
    Stop,
    Destroy,
    State,
    Capabilities,
    Create,
    Set,
    BatchSet,
    BatchGet,
    OrderedWrite,
    LaunchName,
    Automations,
    DeleteAutomation,
    UpdateAutomation,
    UpdateAutomations,
    PrepareMeters,
    ReadMeters,
    MixerStatus,
    MixerPrepare,
    MixerPublish,
    MixerCancel,
    MixerInspect,
    MixerString,
    MixerNumeric,
    RouteStatus,
    RoutePrepare,
    RoutePublish,
    RouteCancel,
    RouteInspect,
    RouteControl,
}

impl Request {
    fn code(self) -> u8 {
        match self {
            Self::Compile => 2,
            Self::Score => 3,
            Self::Option => 4,
            Self::Start => 0x0b,
            Self::StartShared => 5,
            Self::SharedPublish => 0x36,
            Self::SharedControl => 0x37,
            Self::OrchestraStatus => 0x50,
            Self::OrchestraPrepare => 0x51,
            Self::OrchestraPublish => 0x52,
            Self::OrchestraCancel => 0x53,
            Self::OrchestraInspect => 0x54,
            Self::SharedRead => 0x38,
            Self::InputBatch => 0x60,
            Self::InputRelease => 0x61,
            Self::InputPanic => 0x62,
            Self::ProjectEvaluate => 0x63,
            Self::InputRead => 0x64,
            Self::SharedTransactionStage => 0x65,
            Self::SharedTransactionDecide => 0x66,
            Self::SharedTransactionRead => 0x67,
            Self::PrepareMeters => 0x0c,
            Self::ReadMeters => 0x0d,
            Self::MixerStatus => 0x40,
            Self::MixerPrepare => 0x41,
            Self::MixerPublish => 0x42,
            Self::MixerCancel => 0x43,
            Self::MixerInspect => 0x44,
            Self::MixerString => 0x45,
            Self::MixerNumeric => 0x46,
            Self::RouteStatus => 0x47,
            Self::RoutePrepare => 0x48,
            Self::RoutePublish => 0x49,
            Self::RouteCancel => 0x4a,
            Self::RouteInspect => 0x4b,
            Self::RouteControl => 0x4c,
            Self::Stop => 6,
            Self::Destroy => 7,
            Self::State => 8,
            Self::Capabilities => 9,
            Self::Create => 0x0a,
            Self::Set => 0x10,
            Self::BatchSet => 0x14,
            Self::BatchGet => 0x15,
            Self::OrderedWrite => 0x16,
            Self::LaunchName => 0x13,
            Self::UpdateAutomation => 0x21,
            Self::DeleteAutomation => 0x22,
            Self::Automations => 0x27,
            Self::UpdateAutomations => 0x28,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Compile => "COMPILE_ORC",
            Self::Score => "READ_SCORE",
            Self::PrepareMeters => "PREPARE_METER_WINDOWS",
            Self::ReadMeters => "READ_METER_WINDOWS",
            Self::MixerStatus => "MIXER_REVISION_STATUS",
            Self::MixerPrepare => "MIXER_REVISION_PREPARE",
            Self::MixerPublish => "MIXER_REVISION_PUBLISH",
            Self::MixerCancel => "MIXER_REVISION_CANCEL",
            Self::MixerInspect => "MIXER_REVISION_INSPECT",
            Self::MixerString => "MIXER_REVISION_STRING",
            Self::MixerNumeric => "MIXER_REVISION_NUMERIC",
            Self::RouteStatus => "MIXER_ROUTING_STATUS",
            Self::RoutePrepare => "MIXER_ROUTING_PREPARE",
            Self::RoutePublish => "MIXER_ROUTING_PUBLISH",
            Self::RouteCancel => "MIXER_ROUTING_CANCEL",
            Self::RouteInspect => "MIXER_ROUTING_INSPECT",
            Self::RouteControl => "MIXER_ROUTING_CONTROL",
            Self::Option => "SET_OPTION",
            Self::Start => "START_QUALIFIED",
            Self::StartShared => "START",
            Self::SharedPublish => "RUNTIME_SCORE_SHARED_PUBLISH",
            Self::SharedControl => "RUNTIME_SCORE_SHARED_CONTROL",
            Self::OrchestraStatus => "ORCHESTRA_REVISION_STATUS",
            Self::OrchestraPrepare => "ORCHESTRA_REVISION_PREPARE",
            Self::OrchestraPublish => "ORCHESTRA_REVISION_PUBLISH",
            Self::OrchestraCancel => "ORCHESTRA_REVISION_CANCEL",
            Self::OrchestraInspect => "ORCHESTRA_REVISION_INSPECT",
            Self::SharedRead => "RUNTIME_SCORE_SHARED_READ",
            Self::InputBatch => "PROJECT_INPUT_BATCH",
            Self::InputRelease => "PROJECT_INPUT_RELEASE",
            Self::InputPanic => "PROJECT_INPUT_PANIC",
            Self::ProjectEvaluate => "PROJECT_EVALUATE",
            Self::InputRead => "PROJECT_INPUT_READ",
            Self::SharedTransactionStage => "SHARED_TRANSACTION_STAGE",
            Self::SharedTransactionDecide => "SHARED_TRANSACTION_DECIDE",
            Self::SharedTransactionRead => "SHARED_TRANSACTION_READ",
            Self::Stop => "STOP",
            Self::Destroy => "DESTROY_ENGINE",
            Self::State => "GET_ENGINE_STATE",
            Self::Capabilities => "GET_CAPABILITIES",
            Self::Create => "CREATE_OWNED_ENGINE",
            Self::Set => "SET_CHANNEL",
            Self::BatchSet => "BATCH_SET_CHANNELS",
            Self::BatchGet => "BATCH_GET_CHANNELS",
            Self::OrderedWrite => "ORDERED_GATE_WRITE",
            Self::LaunchName => "GET_SHM_NAME",
            Self::UpdateAutomation => "UPDATE_AUTOMATION",
            Self::DeleteAutomation => "DELETE_AUTOMATION",
            Self::Automations => "BATCH_CREATE_AUTOMATIONS",
            Self::UpdateAutomations => "BATCH_UPDATE_AUTOMATIONS",
        }
    }
}

pub(super) fn request(kind: Request, payload: &[u8]) -> Result<Vec<u8>, EngineError> {
    if payload.len() > MAX_REQUEST {
        return Err(EngineError::InvalidInput("request exceeds 4 MiB".into()));
    }
    let mut bytes = Vec::with_capacity(5 + payload.len());
    bytes.push(kind.code());
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    Ok(bytes)
}

pub(super) fn reply(kind: Request, bytes: &[u8]) -> Result<&[u8], EngineError> {
    let (header, payload) = bytes
        .split_at_checked(5)
        .ok_or(EngineError::Protocol("short reply header"))?;
    let length = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if payload.len() != length || bytes.len() > MAX_REPLY {
        return Err(EngineError::Protocol("invalid reply length"));
    }
    match header[0] {
        0 => Ok(payload),
        1 => Err(EngineError::Rejected {
            command: kind.name(),
            message: std::str::from_utf8(payload)
                .map_err(|_| EngineError::Protocol("invalid diagnostic UTF-8"))?
                .to_owned(),
        }),
        _ => Err(EngineError::Protocol("unknown reply status")),
    }
}

pub(super) fn ack(payload: &[u8]) -> Result<(), EngineError> {
    if payload.is_empty() {
        Ok(())
    } else {
        Err(EngineError::Protocol("unexpected acknowledgement payload"))
    }
}

pub(super) fn capabilities(payload: &[u8]) -> Result<Value, EngineError> {
    let invalid = || EngineError::Protocol("invalid capability document");
    let data: Value = serde_json::from_slice(payload).map_err(|_| invalid())?;
    if data["schemaVersion"].as_u64() != Some(1) {
        return Err(EngineError::Protocol("unsupported capability schema"));
    }
    if data["protocolVersion"].as_u64() != Some(2) {
        return Err(EngineError::Protocol("unsupported protocol version"));
    }
    for field in ["engineVersion", "sourceRevision"] {
        if data[field].as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(invalid());
        }
    }
    let features = data["features"].as_array().ok_or_else(invalid)?;
    if features.iter().any(|feature| !feature.is_string()) {
        return Err(invalid());
    }
    for (feature, message) in [
        (
            "automation-decimal-v1",
            "missing exact automation decimal capability",
        ),
        ("engine-state-v1", "missing engine state capability"),
        ("channel-bridge-v1", "missing channel bridge capability"),
        ("owner-liveness-v1", "missing owner lifetime capability"),
        (
            "qualified-ordinary-start-v1",
            "missing qualified ordinary startup capability",
        ),
        (
            "batch-automations-v1",
            "missing batch automations capability",
        ),
    ] {
        if !features.iter().any(|f| f == feature) {
            return Err(EngineError::Protocol(message));
        }
    }
    Ok(data)
}

pub(super) fn state(payload: &[u8]) -> Result<EngineState, EngineError> {
    Ok(state_report(payload)?.state)
}

/// A count alone is not a cause. A failed performer can also leave a positive
/// counter behind. Only the final, authoritative poll may act on this reason.
pub(super) struct StateReport {
    pub state: EngineState,
    pub failed_by_count: Option<u32>,
}

pub(super) fn state_report(payload: &[u8]) -> Result<StateReport, EngineError> {
    let invalid = || EngineError::Protocol("invalid state snapshot");
    if payload.len() > MAX_EVENT {
        return Err(invalid());
    }
    let data: Value = serde_json::from_slice(payload).map_err(|_| invalid())?;
    let lifecycle = match data["state"].as_str() {
        Some("empty") => Lifecycle::Empty,
        Some("ready") => Lifecycle::Ready,
        Some("running") => Lifecycle::Running,
        Some("stopped") => Lifecycle::Stopped,
        _ => return Err(invalid()),
    };
    let stop_reason = match data["stopReason"].as_str() {
        Some("none") => StopReason::None,
        Some("completed") => StopReason::Completed,
        Some("stop-requested") => StopReason::Requested,
        Some("destroyed") => StopReason::Destroyed,
        Some("error") => StopReason::Error,
        _ => return Err(invalid()),
    };
    let running = data["running"].as_bool().ok_or_else(invalid)?;
    let engine_created = data["engineCreated"].as_bool().ok_or_else(invalid)?;
    let sample_rate = data["sampleRate"]
        .as_f64()
        .filter(|r| r.is_finite() && *r >= 0.)
        .ok_or_else(invalid)?;
    let ksmps = data["ksmps"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(invalid)?;
    if running && (!engine_created || sample_rate == 0. || ksmps == 0) {
        return Err(invalid());
    }
    let snapshot = EngineState {
        lifecycle,
        stop_reason,
        engine_created,
        running,
        sample_frames: data["sampleFrames"].as_u64().ok_or_else(invalid)?,
        sample_rate,
        ksmps,
        sequence: data["sequence"].as_u64().ok_or_else(invalid)?,
        pass_id: data
            .get("passId")
            .map(|v| v.as_u64().ok_or_else(invalid))
            .transpose()?,
        csound_errors: data
            .get("csoundErrors")
            .filter(|v| !v.is_null())
            .map(|v| {
                v.as_u64()
                    .and_then(|x| u32::try_from(x).ok())
                    .ok_or_else(invalid)
            })
            .transpose()?,
        meters: None,
        dynamic_meters: None,
        meters_unavailable: false,
        output: Vec::new(),
        last_error: data["lastError"].as_str().ok_or_else(invalid)?.to_owned(),
    };
    let count = snapshot
        .csound_errors
        .filter(|&n| n > 0 && n <= i32::MAX as u32);
    let failed_pass = lifecycle == Lifecycle::Stopped
        && stop_reason == StopReason::Error
        && engine_created
        && !running
        && snapshot.pass_id.is_some_and(|id| id > 0);
    let counted = match data.get("failureReason") {
        Some(reason) if reason == "csound-errors" => {
            if !failed_pass || count.is_none() {
                return Err(invalid());
            }
            count
        }
        // Pre-extension ordinary-terminal-v1 servers supply the same count
        // and pass ID. Match the complete message before appending output.
        None if failed_pass => count
            .filter(|n| snapshot.last_error == format!("Csound reported {n} performance error(s)")),
        _ => None,
    };
    Ok(StateReport {
        state: snapshot,
        failed_by_count: counted,
    })
}

pub(super) fn event(topic: &[u8], payload: &[u8]) -> Result<EngineState, EngineError> {
    if topic != TOPIC {
        return Err(EngineError::Protocol("unexpected event topic"));
    }
    state(payload)
}

/// One entry of a published meter frame: the channel key up to its first
/// NUL plus the little-endian RMS and peak lanes of that channel.
pub(super) struct MeterEntry<'a> {
    pub(super) key: &'a [u8],
    pub(super) rms: &'a [u8],
    pub(super) peak: &'a [u8],
}

/// Validated header of one `engine.meters` frame. Entry layout follows
/// ZmqHandler::publishMeterFrame and any mismatch in the fixed lengths is a
/// defect, not a transport error.
pub(super) struct MeterFrame<'a> {
    pub(super) sequence: u32,
    pub(super) nchnls: usize,
    entries: &'a [u8],
    count: usize,
}

impl MeterFrame<'_> {
    pub(super) fn count(&self) -> usize {
        self.count
    }

    pub(super) fn entry(&self, index: usize) -> Option<MeterEntry<'_>> {
        // Exactly one entry, so neither value block can borrow the bytes
        // of a following channel.
        let size = 64 + self.nchnls * 16;
        let start = index.checked_mul(size)?;
        let entry = self.entries.get(start..start.checked_add(size)?)?;
        let (key, values) = entry.split_at_checked(64)?;
        let (rms, peak) = values.split_at_checked(self.nchnls * 8)?;
        let key = key.split(|&b| b == 0).next().unwrap_or(key);
        Some(MeterEntry { key, rms, peak })
    }
}

pub(super) fn meter_frame(payload: &[u8]) -> Option<MeterFrame<'_>> {
    let (head, entries) = payload.split_at_checked(8)?;
    let sequence = u32::from_le_bytes(head[..4].try_into().ok()?);
    let count = u16::from_le_bytes(head[4..6].try_into().ok()?) as usize;
    let nchnls = u16::from_le_bytes(head[6..8].try_into().ok()?) as usize;
    let expected = count.checked_mul(64 + nchnls * 16)?;
    if count == 0 || entries.len() != expected {
        return None;
    }
    Some(MeterFrame {
        sequence,
        nchnls,
        entries,
        count,
    })
}

pub(super) fn validate_channel(name: &str, value: f64) -> Result<(), EngineError> {
    if name.is_empty() || name.len() > 63 || name.contains('\0') || !value.is_finite() {
        return Err(EngineError::InvalidInput(
            "invalid control channel name or value".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate(program: &EngineProgram) -> Result<(), EngineError> {
    for text in [&program.orchestra, &program.score] {
        if text.trim().is_empty() || text.len() > MAX_REQUEST || text.contains('\0') {
            return Err(EngineError::InvalidInput(
                "empty, oversized or NUL-containing orchestra or score".into(),
            ));
        }
    }
    if program.channels.len() > MAX_CHANNELS {
        return Err(EngineError::InvalidInput(
            "more than 4096 control channels".into(),
        ));
    }
    let mut names = HashSet::new();
    let mut active = 0;
    let mut points = 0;
    for channel in &program.channels {
        validate_channel(&channel.name, channel.initial)?;
        if !names.insert(&channel.name) {
            return Err(EngineError::InvalidInput(format!(
                "duplicate control channel {}",
                channel.name
            )));
        }
        let Some(curve) = &channel.automation else {
            continue;
        };
        active += 1;
        if active > MAX_AUTOMATIONS {
            return Err(EngineError::InvalidInput(
                "more than 256 active automations".into(),
            ));
        }
        if curve.points.len() > MAX_POINTS - points {
            return Err(EngineError::InvalidInput(
                "more than 65536 automation points".into(),
            ));
        }
        points += curve.points.len();
        validate_curve(&channel.name, curve).map_err(EngineError::InvalidInput)?;
    }
    Ok(())
}

pub(super) fn validate_curve(name: &str, curve: &Curve) -> Result<(), String> {
    if curve.points.len() < 2
        || curve
            .points
            .iter()
            .any(|(time, value)| !time.is_finite() || *time < 0. || !value.is_finite())
        || curve.points.windows(2).any(|pair| pair[0].0 > pair[1].0)
    {
        return Err(format!("invalid curve points for {name}"));
    }
    if !EngineControl::is_canonical_resolution(&curve.resolution) {
        return Err(format!("invalid decimal for {name}"));
    }
    Ok(())
}

pub(super) fn channel_set(name: &str, value: f64) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(name.len() + 9);
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&value.to_le_bytes());
    bytes
}

pub(super) fn qualified_start(writer: &[u8; 16], entries: &[Control]) -> Vec<u8> {
    let mut bytes = writer.to_vec();
    bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries {
        bytes.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        bytes.extend_from_slice(entry.name.as_bytes());
        bytes.extend_from_slice(&entry.initial.to_le_bytes());
    }
    bytes
}

pub(super) fn automate(name: &str, curve: &Curve) -> Vec<u8> {
    let mut bytes = Vec::new();
    append_automation(&mut bytes, name, curve);
    bytes
}

pub(super) fn automations(entries: &[(&str, &Curve)]) -> Vec<u8> {
    let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
    for (name, curve) in entries {
        append_automation(&mut bytes, name, curve);
    }
    bytes
}

fn append_automation(bytes: &mut Vec<u8>, name: &str, curve: &Curve) {
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes.push(match curve.kind {
        CurveKind::Step => 0,
        CurveKind::Linear => 1,
        CurveKind::Exponential => 2,
    });
    bytes.push(1);
    bytes.extend_from_slice(&(curve.resolution.len() as u32).to_le_bytes());
    bytes.extend_from_slice(curve.resolution.as_bytes());
    bytes.extend_from_slice(&(curve.points.len() as u32).to_le_bytes());
    for (time, value) in &curve.points {
        bytes.extend_from_slice(&time.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

pub(super) fn automation_reply(
    payload: &[u8],
    count: usize,
    installed: &mut HashSet<u32>,
) -> Result<Vec<u32>, EngineError> {
    validate_count(payload, count, 4)?;
    payload[2..]
        .chunks_exact(4)
        .map(|bytes| {
            let id = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if id == 0 || !installed.insert(id) {
                return Err(EngineError::Protocol("invalid automation receipt ID"));
            }
            Ok(id)
        })
        .collect()
}

fn validate_count(payload: &[u8], count: usize, item_bytes: usize) -> Result<(), EngineError> {
    if payload.len() != 2 + count * item_bytes || payload[..2] != (count as u16).to_le_bytes() {
        return Err(EngineError::Protocol("invalid batch receipt count"));
    }
    Ok(())
}

#[cfg(test)]
pub(super) const CAPABILITIES: &str = r#"{"schemaVersion":1,"engineVersion":"0.1.0","protocolVersion":2,"sourceRevision":"test","features":["engine-state-v1","channel-bridge-v1","automation-decimal-v1","owner-liveness-v1","qualified-ordinary-start-v1","batch-automations-v1"]}"#;

#[cfg(test)]
mod tests {
    use super::*;
    const FINISHED: &[u8] = br#"{"state":"stopped","stopReason":"completed","engineCreated":true,"running":false,"sampleFrames":88200,"sampleRate":44100,"ksmps":64,"sequence":3,"lastError":""}"#;

    fn curve() -> Curve {
        Curve {
            kind: CurveKind::Linear,
            resolution: "0.250".into(),
            points: vec![(0., 1.), (2., -1.)],
        }
    }

    #[test]
    fn exact_v2_automation_and_channel_frames() {
        let bytes = automations(&[("x", &curve())]);
        let expected = [
            0x27, 51, 0, 0, 0, // request envelope
            1, 0, // batch count
            b'x', 0, 1, 1, // channel name, linear, enabled
            5, 0, 0, 0, b'0', b'.', b'2', b'5', b'0', // exact decimal incl. trailing zero
            2, 0, 0, 0, // number of points
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xf0, 0x3f, // (0, 1)
            0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 0, 0, 0, 0xf0, 0xbf, // (2, -1)
        ];
        // The envelope length is the batch count plus the entry.
        assert_eq!(request(Request::Automations, &bytes).unwrap(), expected);
        let mut batch_update = expected;
        batch_update[0] = 0x28;
        assert_eq!(
            request(Request::UpdateAutomations, &bytes).unwrap(),
            batch_update
        );
        assert_eq!(
            request(Request::UpdateAutomation, &automate("x", &curve())).unwrap(),
            [&[0x21, 49, 0, 0, 0][..], &expected[7..]].concat()
        );
        assert_eq!(
            request(Request::Set, &channel_set("Ã", -1.)).unwrap(),
            [16, 11, 0, 0, 0, 0xc3, 0x83, 0, 0, 0, 0, 0, 0, 0, 0xf0, 0xbf]
        );
        let seed = qualified_start(
            &[1; 16],
            &[Control {
                name: "Ã".into(),
                initial: -1.,
                manual_locked: false,
                automation: None,
            }],
        );
        assert_eq!(&seed[..16], &[1; 16]);
        assert_eq!(
            &seed[16..],
            &[1, 0, 2, 0, 0xc3, 0x83, 0, 0, 0, 0, 0, 0, 0xf0, 0xbf]
        );
    }

    #[test]
    fn capabilities_events_and_replies_reject_shape_errors() {
        capabilities(CAPABILITIES.as_bytes()).unwrap();
        assert!(matches!(
            capabilities(
                CAPABILITIES
                    .replace("\"protocolVersion\":2", "\"protocolVersion\":1")
                    .as_bytes()
            ),
            Err(EngineError::Protocol("unsupported protocol version"))
        ));
        assert!(matches!(
            capabilities(
                CAPABILITIES
                    .replace("automation-decimal-v1", "automation-v1")
                    .as_bytes()
            ),
            Err(EngineError::Protocol(
                "missing exact automation decimal capability"
            ))
        ));
        let snapshot = event(TOPIC, FINISHED).unwrap();
        assert_eq!(snapshot.lifecycle, Lifecycle::Stopped);
        assert_eq!(snapshot.stop_reason, StopReason::Completed);
        assert_eq!(snapshot.sample_frames, 88200);
        assert!(event(b"engine.state.extra", FINISHED).is_err());
        assert!(event(TOPIC, &FINISHED[..FINISHED.len() - 1]).is_err());
        assert!(event(TOPIC, &vec![b' '; MAX_EVENT + 1]).is_err());
        for bad in [
            &[0, 1, 0, 0, 0][..],
            &[0, 0, 0, 0, 0, 1],
            &[2, 0, 0, 0, 0],
            &[0, 0],
        ] {
            assert!(matches!(
                reply(Request::Stop, bad),
                Err(EngineError::Protocol(_))
            ));
        }
        assert!(matches!(
            reply(Request::Stop, &[1, 3, 0, 0, 0, b'b', b'a', b'd']),
            Err(EngineError::Rejected { command: "STOP", message }) if message == "bad"
        ));
        assert!(reply(Request::Start, &vec![0; MAX_REPLY + 1]).is_err());
        assert!(request(Request::Score, &vec![0; MAX_REQUEST + 1]).is_err());

        let mut installed = HashSet::new();
        automation_reply(&[1, 0, 3, 0, 0, 0], 1, &mut installed).unwrap();
        assert!(automation_reply(&[1, 0, 3, 0, 0, 0], 1, &mut installed).is_err());
        assert!(automation_reply(&[1, 0, 4, 0, 0, 0], 2, &mut installed).is_err());
    }

    fn meter_entry_bytes(key: &str, rms: &[f64], peak: &[f64], nchnls: u16) -> Vec<u8> {
        let mut entry = vec![0; 64];
        let len = key.len().min(63);
        entry[..len].copy_from_slice(&key.as_bytes()[..len]);
        for lane in 0..nchnls as usize {
            entry.extend_from_slice(&rms.get(lane).copied().unwrap_or(0.).to_le_bytes());
        }
        for lane in 0..nchnls as usize {
            entry.extend_from_slice(&peak.get(lane).copied().unwrap_or(0.).to_le_bytes());
        }
        entry
    }

    fn meter_frame_bytes(sequence: u32, nchnls: u16, entries: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&sequence.to_le_bytes());
        bytes.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&nchnls.to_le_bytes());
        bytes.extend(entries.concat());
        bytes
    }

    #[test]
    fn meter_frames_yield_entries_up_to_the_first_nul() {
        let frame = meter_frame_bytes(
            7,
            2,
            &[
                meter_entry_bytes("sub_Master", &[0.25, 0.5], &[0.5, 0.75], 2),
                meter_entry_bytes("route_3_9", &[1.], &[2.], 2),
            ],
        );
        let parsed = meter_frame(&frame).unwrap();
        assert_eq!(parsed.sequence, 7);
        assert_eq!(parsed.nchnls, 2);
        assert_eq!(parsed.count(), 2);
        let first = parsed.entry(0).unwrap();
        assert_eq!(first.key, b"sub_Master");
        let rms: Vec<u8> = [0.25f64, 0.5]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(first.rms, rms);
        let peak: Vec<u8> = [0.5f64, 0.75]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        assert_eq!(first.peak, peak);
        let second = parsed.entry(1).unwrap();
        assert_eq!(second.key, b"route_3_9");
        assert!(parsed.entry(2).is_none());

        for bad in [
            Vec::new(),
            vec![0; 7],
            meter_frame_bytes(0, 0, &[]),
            {
                let mut short =
                    meter_frame_bytes(1, 2, &[meter_entry_bytes("x", &[1., 1.], &[1., 1.], 2)]);
                short.truncate(8 + 64 + 16);
                short
            },
            {
                let mut extra = meter_frame_bytes(1, 1, &[meter_entry_bytes("x", &[1.], &[1.], 1)]);
                extra.push(0);
                extra
            },
        ] {
            assert!(meter_frame(&bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn validates_total_capacity_and_preserves_equal_times() {
        let mut controls: Vec<_> = (0..=MAX_AUTOMATIONS)
            .map(|i| Control {
                name: format!("x{i}"),
                initial: 1.,
                manual_locked: false,
                automation: Some(curve()),
            })
            .collect();
        let last = controls.pop().unwrap();
        controls[0].automation.as_mut().unwrap().points[1].0 = 0.;
        let mut program = EngineProgram {
            orchestra: "instr 1\nendin".into(),
            score: "e".into(),
            channels: controls,
        };
        validate(&program).unwrap();
        program.channels.push(last);
        assert!(
            matches!(validate(&program), Err(EngineError::InvalidInput(message)) if message.contains("256 active automations"))
        );
        program.channels.pop();
        program.channels[0].automation.as_mut().unwrap().points[1].1 = f64::NAN;
        assert!(validate(&program).is_err());
        program.channels[0].automation.as_mut().unwrap().points[1].1 = 1.;
        program.channels[0].automation.as_mut().unwrap().resolution = "+0.250".into();
        assert!(validate(&program).is_err());
    }
}
