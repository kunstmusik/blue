//! Public launcher commands and co-temporal native state.

use super::ScheduledTransport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ClipGrid {
    Immediate,
    Bar,
    Half,
    Beat,
    Eighth,
    Sixteenth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ClipEntry {
    FromStart,
    FromClip,
    FromProject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipSource {
    Score,
    Clip(u64),
    Stopped,
}

impl ClipSource {
    pub(crate) fn wire(self) -> (u8, u64) {
        match self {
            Self::Score => (0, 0),
            Self::Clip(instance) => (1, instance),
            Self::Stopped => (2, 0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipLaunch {
    pub track_key: u32,
    pub instance_id: u64,
    pub entry: ClipEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipChange {
    pub track_key: u32,
    pub source: ClipSource,
    pub entry: ClipEntry,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipCrossing {
    pub frame: u64,
    pub beat: f64,
    pub pass: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipPending {
    pub command_id: u64,
    pub source: ClipSource,
    pub crossing: Option<ClipCrossing>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipTrackState {
    pub track_key: u32,
    pub source: ClipSource,
    pub pending: Option<ClipPending>,
    /// (Elapsed phase, cycle length) in output frames.
    pub phase_frames: Option<(f64, f64)>,
}

/// Admission to a particular private owner and transport generation. Use
/// the corresponding native result or effect to learn the command outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipTicket {
    pub(crate) owner: u64,
    pub(crate) generation: u64,
    pub(crate) id: u64,
    pub(crate) run: u64,
    pub(crate) kind: u8,
    pub(crate) crossing: Option<ClipCrossing>,
}

impl ClipTicket {
    pub fn id(self) -> u64 {
        self.id
    }
    pub fn run_token(self) -> u64 {
        self.run
    }
    pub fn crossing(self) -> Option<ClipCrossing> {
        self.crossing
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipResultCode {
    Reserved,
    Ready,
    Applied,
    Cancelled,
    Missed,
    Rejected,
    Stale,
    Expired,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipMember {
    pub track_key: u32,
    pub source: ClipSource,
    pub entry_beat: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipReceipt {
    pub command_id: u64,
    pub code: ClipResultCode,
    pub reason_code: u8,
    pub frame_order: Option<(u64, u32)>,
    pub crossing: Option<ClipCrossing>,
    pub run_token: u64,
    pub members: Vec<ClipMember>,
    pub target_command: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipEffect {
    pub sequence: u64,
    pub receipt: ClipReceipt,
    /// Number of actual outgoing activation releases observed by native.
    pub releases: u32,
}

/// Negotiated engine limits for shared Clip graphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipLimits {
    pub bytes: usize,
    pub events: usize,
    pub clips: usize,
    pub tracks: usize,
}

impl Default for ClipLimits {
    fn default() -> Self {
        Self {
            bytes: 4 * 1024 * 1024,
            events: 8192,
            clips: 128,
            tracks: 128,
        }
    }
}

#[derive(Debug)]
pub struct ClipSessionState {
    pub frame: u64,
    pub run_token: u64,
    pub beat: f64,
    pub pass: u64,
    pub applied_revision: u32,
    pub applied_wire_revision: u64,
    pub limits: ClipLimits,
    pub retained_clips: Vec<u64>,
    /// True while at least one submitted control command has not yet been
    /// retired by the engine audio thread.
    pub commands_in_flight: bool,
    pub sample_rate: f64,
    pub ksmps: u32,
    pub transport: ScheduledTransport,
    pub score_participating: bool,
    pub audition_active: bool,
    pub loop_range: Option<(f64, f64)>,
    pub tracks: Vec<ClipTrackState>,
    /// Current retained command outcomes. Admissions may precede these.
    pub results: Vec<ClipReceipt>,
    /// New applied evidence since the previous successful observation.
    pub effects: Vec<ClipEffect>,
    pub output: Vec<u8>,
    /// Advisory shared-session readings in layout request order, when the
    /// launch configured `shared_meters`.
    pub meters: Option<super::super::MeterWindow>,
    /// A defect retired the shared readings for this observation.
    pub meters_unavailable: bool,
}

impl ClipSessionState {
    /// Whether a session may report shared readings. A frame published just
    /// before a park can still be queued on the subscriber, so a parked
    /// transport reports nothing that arrived earlier. A powered session
    /// renders live input for its whole life, and a Clip track can keep
    /// sounding under a parked Score, so both keep the readings live.
    pub fn meters_reporting(transport: ScheduledTransport, powered: bool, sounding: bool) -> bool {
        powered
            || sounding
            || !matches!(
                transport,
                ScheduledTransport::Parked | ScheduledTransport::Completed
            )
    }

    /// The host applies this rule to every observation, so a reader must
    /// also stop showing earlier readings whenever this returns false.
    pub fn reports_meters(&self, powered: bool) -> bool {
        Self::meters_reporting(
            self.transport,
            powered,
            self.tracks
                .iter()
                .any(|track| track.source != ClipSource::Stopped),
        )
    }
}

#[derive(Debug, Clone)]
pub(crate) enum ClipAction {
    Reserve(Vec<ClipChange>, ClipGrid, bool),
    Ready(ClipTicket),
    Cancel(ClipTicket, Option<u32>),
    StopClip { track: u32, instance: u64 },
    StopAll(ClipGrid),
    PlayScore,
    StartScore { start: f64, end: Option<f64> },
    JoinScore,
    Pause(u64),
    Resume(u64),
    Park(u64),
    Seek(f64),
    SetLoop(Option<(f64, f64)>),
    Stop,
}

impl ClipAction {
    pub(crate) fn kind(&self) -> u8 {
        match self {
            Self::Reserve(..) => 8,
            Self::Ready(_) => 9,
            Self::Cancel(..) => 10,
            Self::StopAll(_) => 11,
            Self::StopClip { .. } => 12,
            Self::PlayScore | Self::StartScore { .. } => 1,
            Self::JoinScore => 7,
            Self::Pause(_) => 2,
            Self::Resume(_) => 3,
            Self::Seek(_) => 4,
            Self::SetLoop(_) => 5,
            Self::Park(_) | Self::Stop => 6,
        }
    }

    pub(crate) fn expected_run(&self) -> Option<u64> {
        match self {
            Self::Pause(run) | Self::Resume(run) | Self::Park(run) => Some(*run),
            _ => None,
        }
    }

    pub(crate) fn target(&self) -> Option<ClipTicket> {
        match self {
            Self::Ready(ticket) | Self::Cancel(ticket, _) => Some(*ticket),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(transport: ScheduledTransport, source: ClipSource) -> ClipSessionState {
        ClipSessionState {
            frame: 0,
            run_token: 0,
            beat: 0.,
            pass: 0,
            applied_revision: 0,
            applied_wire_revision: 0,
            limits: ClipLimits::default(),
            retained_clips: Vec::new(),
            commands_in_flight: false,
            sample_rate: 0.,
            ksmps: 0,
            transport,
            score_participating: false,
            audition_active: false,
            loop_range: None,
            tracks: vec![ClipTrackState {
                track_key: 0,
                source,
                pending: None,
                phase_frames: None,
            }],
            results: Vec::new(),
            effects: Vec::new(),
            output: Vec::new(),
            meters: None,
            meters_unavailable: false,
        }
    }

    #[test]
    fn only_a_parked_unpowered_silent_session_reports_nothing() {
        use ScheduledTransport::*;
        for transport in [Playing, Paused, Draining] {
            assert!(state(transport, ClipSource::Stopped).reports_meters(false));
        }
        assert!(!state(Parked, ClipSource::Stopped).reports_meters(false));
        assert!(!state(Completed, ClipSource::Stopped).reports_meters(false));
        // Live input and a sounding Clip track keep the engine rendering.
        assert!(state(Parked, ClipSource::Stopped).reports_meters(true));
        assert!(state(Parked, ClipSource::Clip(7)).reports_meters(false));
        assert!(state(Completed, ClipSource::Score).reports_meters(true));
    }
}
