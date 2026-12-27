//! Narrow desktop view of the shared Score transport.
pub(super) mod clips;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
pub(super) mod transaction;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
pub(super) mod wire;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduledTransport {
    Parked,
    Playing,
    Paused,
    Draining,
    Completed,
}

#[derive(Debug)]
pub struct ScheduledState {
    pub frame: u64,
    pub origin_frame: u64,
    pub run_token: u64,
    pub beat: f64,
    pub pass: u64,
    pub requested_revision: u32,
    pub applied_revision: u32,
    pub sample_rate: f64,
    pub ksmps: u32,
    pub transport: ScheduledTransport,
    pub output: Vec<u8>,
    pub orchestra: Option<OrchestraState>,
    /// Advisory shared-session readings in layout request order, when the
    /// launch configured `shared_meters`.
    pub meters: Option<super::MeterWindow>,
    /// A defect retired the shared readings for this observation.
    pub meters_unavailable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrchestraApplied {
    Unchanged,
    Applied {
        request: u64,
        revision: u64,
        frame: u64,
        order: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrchestraRollback {
    pub request: u64,
    pub frame: u64,
    pub target: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrchestraState {
    pub revision: u64,
    /// Whether the original owner accepts new onsets. Held notes retain leases.
    pub active: bool,
    /// Last adopted structural request, or zero for the original owner.
    pub owner_request: u64,
    /// Confirmed body, retained across withdrawal. Zero means startup.
    pub sounding_request: u64,
    pub last_rollback: Option<OrchestraRollback>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScheduledApplied {
    pub revision: u32,
    pub frame: u64,
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(super) struct StockPreparation {
    pub(super) revision: u32,
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) tempo: Vec<blue_data::time::TempoPoint>,
    pub(super) rate: f64,
    pub(super) quantum: u32,
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
impl StockPreparation {
    pub(super) fn new(
        score: &blue_data::project::StockScore,
        program: &super::EngineProgram,
    ) -> Result<Self, super::EngineError> {
        use super::EngineError;
        let markers = [
            ";@blue-score-host-v1",
            ";@blue-score-clips-v2",
            ";@blue-clip-targets",
            ";@blue-score-shared-v1",
            ";@blue-score-shared-stock-v1",
        ];
        if markers.iter().any(|marker| {
            program
                .orchestra
                .lines()
                .filter(|line| line == marker)
                .count()
                != 1
        }) {
            return Err(EngineError::UnsupportedCapability(
                "Missing or ambiguous shared stock Score startup declarations",
            ));
        }
        let value = |label| {
            program.orchestra.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name.trim() == label).then_some(value.trim())
            })
        };
        let rate: f64 = value("sr").and_then(|v| v.parse().ok()).unwrap_or(0.);
        let quantum: u32 = value("ksmps").and_then(|v| v.parse().ok()).unwrap_or(0);
        let channels: u32 = value("nchnls").and_then(|v| v.parse().ok()).unwrap_or(0);
        if !rate.is_finite()
            || rate <= 0.
            || quantum == 0
            || !(1..=256).contains(&channels)
            || u64::from(quantum) * u64::from(channels) > i32::MAX as u64
        {
            return Err(EngineError::UnsupportedCapability(
                "Incompatible shared stock Score startup layout",
            ));
        }

        let start = score.plan.render_start;
        let end = score.end_beat;
        if !start.is_finite() || start < 0. || !end.is_finite() || end < start {
            return Err(EngineError::InvalidInput(
                "Invalid shared stock Score range".into(),
            ));
        }
        wire::validate_stock_tempo(&score.tempo)?;
        // Match RuntimeScoreSession::validFrame on the absolute shared clock
        // before the first publication. The unbounded sentinel is the start.
        let clock = blue_data::time::TempoMap::new(true, score.tempo.clone())
            .map_err(|reason| EngineError::InvalidInput(reason.into()))?;
        let frames = clock.beats_to_seconds(end) * rate;
        if !(0.0..=(1_u64 << 52) as f64).contains(&frames) {
            return Err(EngineError::UnsupportedCapability(
                "Shared stock Score exceeds the native frame budget",
            ));
        }
        Ok(Self {
            revision: score.plan.revision,
            start,
            end,
            tempo: score.tempo.clone(),
            rate,
            quantum,
        })
    }
}
