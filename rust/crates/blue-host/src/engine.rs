//! Private Blue Engine session. The worker is the only
//! owner of the child and its non-reconnecting IPC sockets. One handle has
//! one launch and one pass. Drop cancels and joins the worker.
pub mod audio_io;
mod startup;
pub use startup::{StartupFailure, StartupPrompt, StartupRecovery};
mod managed_input;
pub use managed_input::{
    EvaluationDisposition, EvaluationLanguage, ManagedInputDisposition, ManagedInputField,
    ManagedInputNote, ManagedInputReceipt,
};
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
mod observation;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
mod protocol;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod session;
mod shared;
#[cfg(windows)]
pub(crate) use session::WindowsFileIdentity;
#[cfg(windows)]
pub use session::{WindowsExportDirectory, WindowsPathIdentity};
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod zmq;
use shared::clips::ClipAction;
pub use shared::clips::{
    ClipChange, ClipCrossing, ClipEffect, ClipEntry, ClipGrid, ClipLaunch, ClipLimits, ClipMember,
    ClipPending, ClipReceipt, ClipResultCode, ClipSessionState, ClipSource, ClipTicket,
    ClipTrackState,
};
pub use shared::{
    OrchestraApplied, OrchestraRollback, OrchestraState, ScheduledApplied, ScheduledState,
    ScheduledTransport,
};

use std::{
    collections::HashSet,
    fmt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::Duration,
};

/// Build the common prefix for standalone CSD, disk and Track rendering.
/// Older engines silently ignore the server's --owner-pid in one-shot mode.
/// Require the dedicated option and never retry without it.
pub fn owned_csound_command(executable: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new(executable);
    clear_engine_profiles(&mut command);
    command
        .args(["--run-csound", "--csound-owner-pid"])
        .arg(std::process::id().to_string())
        .arg("--");
    command
}

/// Remove inherited capture and profiling hooks for both server and
/// standalone launches. Tests opt in explicitly after this boundary.
pub fn clear_engine_profiles(command: &mut std::process::Command) {
    for name in [
        "BLUE_EXAMPLE_MASTER_CAPTURE_PATH",
        "BLUE_EXAMPLE_MASTER_CAPTURE_PACED",
        "BLUE_LIVE_MIXER_CAPTURE_PATH",
        "BLUE_SHARED_PLAYBACK_CAPTURE_PATH",
        "BLUE_SHARED_PLAYBACK_TEST_PROFILE",
        "BLUE_LIVE_MIXER_CPU_PATH",
        "BLUE_LIVE_MIXER_CPU_WINDOW",
        "BLUE_LIVE_MIXER_PREP_TIMING",
        "BLUE_LIVE_MIXER_SEND_CAPTURE_TOKEN",
        "BLUE_RUNTIME_SCORE_PROFILE_BLOCKS",
        "BLUE_SCORE_PROFILE",
        "BLUE_SCORE_PROFILE_END",
        "BLUE_ENGINE_METER_REQUEST",
        "BLUE_RUNTIME_SCORE_TEST_PROFILE",
    ] {
        command.env_remove(name);
    }
}

#[cfg(windows)]
use crate::conventional_path as normalize_windows_path;

#[test]
fn inherited_capture_and_profiling_are_not_launch_options() {
    let mut command = std::process::Command::new("engine");
    for key in [
        "BLUE_LIVE_MIXER_CPU_PATH",
        "BLUE_LIVE_MIXER_PREP_TIMING",
        "BLUE_LIVE_MIXER_CAPTURE_PATH",
        "BLUE_EXAMPLE_MASTER_CAPTURE_PATH",
        "BLUE_ENGINE_METER_REQUEST",
        "BLUE_SHARED_PLAYBACK_TEST_PROFILE",
        "BLUE_RUNTIME_SCORE_TEST_PROFILE",
    ] {
        command.env(key, "sentinel");
    }
    command.env("LIBCSOUND_PATH", "provided");
    clear_engine_profiles(&mut command);
    let retained: Vec<_> = command
        .get_envs()
        .filter_map(|(key, value)| value.map(|_| key))
        .collect();
    assert_eq!(retained, ["LIBCSOUND_PATH"]);
}

/// Managed transport used to connect `blue-host` to its private `blue-engine` child.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EngineTransport {
    /// Unix IPC sockets on macOS/Linux; loopback TCP (`127.0.0.1`) on Windows.
    #[default]
    PlatformDefault,
    #[cfg(unix)]
    UnixIpc,
    /// Requires CURVE support in libzmq and --curve-stdin-v1 in Blue Engine.
    LoopbackTcp,
}

#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// Explicit desktop playback. Proof sessions default to the null backend.
    pub project: Option<ProjectOutput>,
    /// The same `"1:{outputs}:{keys}"` manifest, read from the advisory
    /// `engine.meters` topic instead of an ordinary meter window request.
    pub shared_meters: Option<String>,
    pub realtime_output: audio_io::RealtimeOutput,
    pub executable: PathBuf,
    /// Explicit path to the separately supplied libzmq 4.3.5 shared library.
    pub zmq_library: PathBuf,
    pub csound_library: Option<PathBuf>,
    pub capture_path: Option<PathBuf>,
    /// Keep the null backend clock during an interactive capture.
    pub paced_capture: bool,
    pub working_directory: Option<PathBuf>,
    pub transport: EngineTransport,
    pub startup_timeout: Duration,
    /// Opt in only for the initial, user-initiated project Play.
    pub startup_recovery: Option<Arc<StartupRecovery>>,
    pub request_timeout: Duration,
    /// A superseded pass can be invalidated even while start is blocking.
    pub cancelled: Arc<AtomicBool>,
}

impl EngineConfig {
    pub fn new(executable: PathBuf, zmq_library: PathBuf) -> Self {
        Self {
            project: None,
            shared_meters: None,
            realtime_output: Default::default(),
            executable,
            zmq_library,
            csound_library: None,
            capture_path: None,
            paced_capture: false,
            working_directory: None,
            transport: EngineTransport::PlatformDefault,
            startup_timeout: Duration::from_secs(10),
            startup_recovery: None,
            request_timeout: Duration::from_secs(2),
            cancelled: Arc::default(),
        }
    }
}

/// Project playback is qualified before the first block. A requested meter
/// layout is part of admission, so a new pass cannot inherit stale meters.
#[derive(Debug, Default, Clone)]
pub struct ProjectOutput {
    pub meter_manifest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pass {
    pub document: String,
    pub revision: u64,
    pub id: u64,
}

#[derive(Debug)]
pub struct EngineProgram {
    pub orchestra: String,
    pub score: String,
    pub channels: Vec<Control>,
}

impl Curve {
    /// Convert an engine projection without losing its decimal resolution.
    pub fn projected(value: &blue_data::project::EngineAutomation, resolution: &str) -> Self {
        use blue_data::project::EngineCurve;
        Self {
            kind: match value.curve {
                EngineCurve::Linear => CurveKind::Linear,
                EngineCurve::Exponential => CurveKind::Exponential,
                EngineCurve::Step => CurveKind::Step,
            },
            resolution: resolution.to_owned(),
            points: value.points.clone(),
        }
    }
}

impl AutomationUpdate {
    /// The definition to install, or none for a released or held channel.
    pub fn defined(value: &blue_data::project::EngineAutomationValue) -> Option<Self> {
        value.automation.as_ref().map(|automation| Self {
            channel: value.channel.clone(),
            curve: Curve::projected(automation, &value.resolution),
        })
    }
}

fn check_catalog(
    plan: &blue_data::project::EnginePlan,
    document: &str,
    revision: u32,
    startup: &blue_data::project::RenderCsdResult,
) -> Result<(), EngineError> {
    if plan.matches_shared_startup(document, revision, startup) {
        Ok(())
    } else {
        Err(EngineError::InvalidInput(
            "The control catalog differs from the shared Score startup".into(),
        ))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn check_clips_catalog(
    score: &blue_data::project::PreparedClipScore,
    plan: Option<&blue_data::project::EnginePlan>,
) -> Result<(), EngineError> {
    if plan.is_some_and(|plan| plan.playback.csd_text != score.startup.csd_text) {
        return Err(EngineError::InvalidInput(
            "The control catalog differs from the launcher startup".into(),
        ));
    }
    Ok(())
}

/// Channels without automation and the gate banks of a shared performance.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn shared_catalog(
    plan: Option<&blue_data::project::EnginePlan>,
) -> (Vec<Control>, Option<GateCatalog>) {
    let Some(plan) = plan else {
        return (Vec::new(), None);
    };
    let channels = plan
        .controls
        .iter()
        .map(|p| Control {
            name: p.channel.clone(),
            initial: p.value,
            manual_locked: p.manual_locked,
            automation: None,
        })
        .collect();
    let gates = plan.playback.mixer_gate_bindings.as_ref();
    (channels, gates.map(GateCatalog::from))
}

fn split_csd(csd: &str) -> Result<(&str, &str), EngineError> {
    // Accept only the compiler's ordinary envelope. Do not split arbitrary
    // project text, raw CSD, or a second embedded orchestra.
    let malformed = || EngineError::InvalidInput("ambiguous generated CSD sections".into());
    let (_, body) = csd
        .split_once("<CsoundSynthesizer>\n\n<CsInstruments>\n")
        .ok_or_else(malformed)?;
    let (orchestra, score) = body
        .split_once("</CsInstruments>\n\n<CsScore>\n\n")
        .ok_or_else(malformed)?;
    let score = score
        .strip_suffix("\n\n</CsScore>\n\n</CsoundSynthesizer>")
        .ok_or_else(malformed)?;
    for marker in [
        "<CsInstruments>",
        "</CsInstruments>",
        "<CsScore>",
        "</CsScore>",
        "<CsoundSynthesizer>",
        "</CsoundSynthesizer>",
    ] {
        if csd.matches(marker).count() != 1 {
            return Err(malformed());
        }
    }
    Ok((orchestra, score))
}

const AUTOMATED_LAUNCH_ONLY: &str = "The saved Send curve requires an automated Clips launcher";

// Check both tags. A caller can replace an ordinary public startup with
// the CSD from a prepared launcher, or vice versa.
fn check_manual_startup(
    startup: &blue_data::project::RenderCsdResult,
    plan: Option<&blue_data::project::EnginePlan>,
) -> Result<(), EngineError> {
    if startup.requires_send_automation() || plan.is_some_and(|p| p.requires_send_automation()) {
        return Err(EngineError::InvalidInput(AUTOMATED_LAUNCH_ONLY.into()));
    }
    Ok(())
}

impl TryFrom<&blue_data::project::EnginePlan> for EngineProgram {
    type Error = EngineError;
    fn try_from(plan: &blue_data::project::EnginePlan) -> Result<Self, Self::Error> {
        check_manual_startup(&plan.playback, Some(plan))?;
        let (orchestra, score) = split_csd(&plan.playback.csd_text)?;
        Ok(EngineProgram {
            orchestra: engine_orchestra(plan, orchestra),
            score: score.to_owned(),
            channels: plan
                .controls
                .iter()
                .map(|p| Control {
                    name: p.channel.clone(),
                    initial: p.value,
                    manual_locked: p.manual_locked,
                    automation: p
                        .automation
                        .as_ref()
                        .map(|a| Curve::projected(a, &p.resolution)),
                })
                .collect(),
        })
    }
}

/// A pass with Machines can also compile replacements for them. This is
/// engine orchestra only, and no exported CSD has it.
fn engine_orchestra(plan: &blue_data::project::EnginePlan, orchestra: &str) -> String {
    format!("{orchestra}{}", plan.engine_helper().unwrap_or_default())
}

#[derive(Debug)]
pub struct Control {
    pub name: String,
    pub initial: f64,
    pub manual_locked: bool,
    pub automation: Option<Curve>,
}

#[derive(Debug)]
pub struct Curve {
    pub kind: CurveKind,
    pub resolution: String,
    pub points: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    Step,
    Linear,
    Exponential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Empty,
    Ready,
    Running,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    None,
    Completed,
    Requested,
    Destroyed,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineState {
    pub lifecycle: Lifecycle,
    pub stop_reason: StopReason,
    pub engine_created: bool,
    pub running: bool,
    pub sample_frames: u64,
    pub sample_rate: f64,
    pub ksmps: u32,
    pub sequence: u64,
    pub last_error: String,
    pub pass_id: Option<u64>,
    pub csound_errors: Option<u32>,
    pub meters: Option<MeterWindow>,
    /// Separately sequenced advisory readings for confirmed new Subchannels.
    pub dynamic_meters: Option<DynamicMeters>,
    /// A complete reply retired the optional meter reader for this pass. For a
    /// session that reads shared meters, a defective frame retired the
    /// readings and a later valid frame restores them.
    pub meters_unavailable: bool,
    /// Bounded new diagnostic bytes received since the previous state poll.
    pub output: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicMeterBinding {
    pub owner: String,
    pub token: u16,
    pub incarnation: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DynamicMeters {
    /// All current dynamic meter owners, even before their first reading.
    pub bindings: Arc<[DynamicMeterBinding]>,
    /// Stereo lanes in binding order. Sequence belongs to the event stream,
    /// independent of the ordinary meter acknowledgement cursor.
    pub window: Option<MeterWindow>,
    /// A defect retired previous readings. A later window may already exist.
    pub unavailable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeterWindow {
    pub sequence: u64,
    /// In request order, each lane contains RMS, latest peak and interval maximum.
    pub lanes: Vec<[f32; 3]>,
}

#[derive(Debug)]
pub enum EngineError {
    UnsupportedPlatform,
    UnsupportedCapability(&'static str),
    InvalidInput(String),
    Transport(String),
    Io(&'static str, std::io::Error),
    Timeout(&'static str),
    Cancelled,
    Protocol(&'static str),
    WrongPeer,
    Rejected {
        command: &'static str,
        message: String,
    },
    Performance(String),
    /// An otherwise completed qualified pass failed solely on its terminal count.
    CsoundErrors {
        count: u32,
        message: String,
    },
    Exited {
        status: std::process::ExitStatus,
        output: String,
    },
    Worker,
}

impl EngineError {
    /// A definitive rejection of the optional companion before startup.
    /// Only this capability refusal can benefit from a smaller routed program.
    pub const SHARED_MIXER_COMPILE_REFUSAL: &'static str =
        "Shared Mixer routing declined by compiler";
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedCapability(reason) => write!(f, "Blue Engine: {reason}"),
            Self::UnsupportedPlatform => {
                write!(
                    f,
                    "Blue Engine managed transport requires macOS, Linux, or Windows"
                )
            }
            Self::InvalidInput(reason) => write!(f, "Invalid engine input: {reason}"),
            Self::Transport(reason) => write!(f, "ZeroMQ: {reason}"),
            Self::Io(operation, error) => write!(f, "{operation}: {error}"),
            Self::Timeout(operation) => write!(f, "Blue Engine timed out during {operation}"),
            Self::Cancelled => write!(f, "Blue Engine pass cancelled"),
            Self::Protocol(reason) => write!(f, "Blue Engine protocol: {reason}"),
            Self::WrongPeer => write!(f, "Blue Engine launch identity did not match"),
            Self::Rejected { command, message } => {
                write!(f, "Blue Engine rejected {command}: {message}")
            }
            Self::Performance(message) | Self::CsoundErrors { message, .. } => {
                write!(f, "Blue Engine performance failed: {message}")
            }
            Self::Exited { status, output } => write!(f, "Blue Engine exited ({status}): {output}"),
            Self::Worker => write!(f, "Blue Engine worker closed"),
        }
    }
}

impl std::error::Error for EngineError {}

/// Failure to deliver an edit to the currently sounding pass. The caller
/// keeps canonical changes in project history and decides how to report them.
#[derive(Debug)]
pub enum DeliveryError {
    /// No request was sent. The pass remains usable.
    InvalidInput(String),
    /// This sidecar or pass has no qualified delivery path for the edit.
    Unsupported,
    /// An exact engine reply reported a rejected or failed operation.
    /// Independently observe the pass lifecycle for terminal performance errors.
    Rejected(String),
    /// The engine proved the request cannot apply. The pass remains usable.
    Fenced,
    /// The write may have reached the performer. The worker retires and
    /// reaps this pass before returning. The caller must require replay.
    Unresolved(EngineError),
}

impl fmt::Display for DeliveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(message) => write!(f, "Invalid live engine edit: {message}"),
            Self::Unsupported => write!(f, "This playback pass lacks qualified live delivery"),
            Self::Rejected(message) => write!(f, "Blue Engine rejected the live write: {message}"),
            Self::Fenced => write!(f, "Blue Engine fenced the live write before it applied"),
            Self::Unresolved(error) => write!(
                f,
                "Live write could not be confirmed. Replay required. {error}"
            ),
        }
    }
}

impl std::error::Error for DeliveryError {}

const MAX_WRITE_CHANNELS: usize = 256;
const MAX_REQUEST: usize = 4 * 1024 * 1024;

type DeliveryResult = Result<(), DeliveryError>;

/// Replacement for one enabled automation installed on this pass. Supply
/// elapsed-second points and the exact resolution from the run's projection.
#[derive(Debug)]
pub struct AutomationUpdate {
    pub channel: String,
    pub curve: Curve,
}

enum Delivery {
    Controls(Vec<(String, f64)>),
    Gates(String, Vec<u8>),
    Automations(Vec<AutomationUpdate>),
    Install(Vec<AutomationUpdate>),
    Remove(String),
    RouteAutomation(DynamicMixerControl, Option<Curve>),
    InsertedGainPreview(InsertedGainControl, Option<f64>),
    InsertedGainUpdate(
        InsertedGainControl,
        Box<blue_data::project::LiveMixerRoutingCandidate>,
        InsertedGainControl,
    ),
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
struct GateCatalog {
    signature: String,
    banks: Vec<[String; 2]>,
    commit: &'static str,
    applied: &'static str,
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
impl From<&blue_data::project::MixerGateBindings> for GateCatalog {
    fn from(bindings: &blue_data::project::MixerGateBindings) -> Self {
        Self {
            signature: bindings.signature.clone(),
            banks: bindings
                .gates
                .iter()
                .map(|gate| gate.bank_symbols.clone())
                .collect(),
            commit: bindings.commit_channel,
            applied: bindings.applied_channel,
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
enum Preparation {
    Scheduled(Box<blue_data::project::ScheduledScore>),
    ManagedInput(Box<blue_data::project::ScheduledScore>),
    LiveOrchestra(Box<blue_data::project::LiveOrchestraPlan>),
    Stock(shared::StockPreparation),
    TrackMedia(Box<crate::PreparedTrackMedia>),
    Clips {
        score: Box<blue_data::project::PreparedClipScore>,
        routing: Option<Box<session::LiveRoutingPreparation>>,
        orchestra: Option<Box<blue_data::project::SharedOrchestraBank>>,
        media: Option<Box<crate::PreparedTrackMedia>>,
        loop_range: Option<(f64, f64)>,
    },
    LiveMixer(session::LiveMixerPreparation),
    LiveRouting(session::LiveRoutingPreparation),
}

struct LauncherRouting<'a> {
    routing: &'a blue_data::project::LiveMixerRoutingStartup,
    orchestra: Option<&'a blue_data::project::SharedOrchestraBank>,
}

enum StockAction {
    State,
    Play,
    Pause,
    Resume,
}

enum Action {
    State,
    Set(String, f64),
    Wait(Duration),
    Stop,
    Replace(Box<blue_data::project::MachineReplacement>),
}

/// One confirmed control in one audible routing graph. A clone keeps its
/// authority only while this exact binding remains installed on the worker.
#[derive(Debug, Clone)]
pub struct DynamicMixerControl(Arc<blue_data::project::DynamicMixerTarget>);

impl DynamicMixerControl {
    pub fn target(&self) -> &blue_data::project::DynamicMixerTarget {
        &self.0
    }
}

#[test]
fn dynamic_balance_cannot_borrow_the_fader_domain_on_the_same_slot() {
    use blue_data::project::{DynamicMixerKind, DynamicMixerTarget};
    let control = |kind, parameter_id: &str, amount| {
        DynamicMixerControl(Arc::new(DynamicMixerTarget {
            owner: "room".into(),
            parameter_id: parameter_id.into(),
            token: 3,
            incarnation: 7,
            amount,
            kind,
        }))
    };
    let balance = control(DynamicMixerKind::Pan, "position", 0.5);
    let fader = control(DynamicMixerKind::Level, "level", -6.);
    for value in [0., 0.5, 1.] {
        assert!(balance.target().accepts(value));
    }
    for value in [-1., 1.01, -96., 12.] {
        assert!(!balance.target().accepts(value));
        assert!(fader.target().accepts(value));
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(!balance.target().accepts(value));
        assert!(!fader.target().accepts(value));
    }
}

/// Receipt for one acknowledged inserted gain curve. Even an identical
/// curve after Undo or on another launch has a different receipt.
#[derive(Debug, Clone)]
pub struct InsertedGainControl(Arc<blue_data::project::LiveMixerGainAutomation>);

impl InsertedGainControl {
    pub fn lane(&self) -> &blue_data::project::LiveMixerGainAutomation {
        &self.0
    }
}

/// Authority for one adopted, enabled cold manual gain. Only clones of
/// the current receipt can write. A new adoption invalidates old previews.
#[derive(Clone)]
pub struct ManualGainControl(Arc<ManualGainBinding>);

struct ManualGainBinding {
    owner: String,
    bindings: Arc<[blue_data::project::LiveMixerGain]>,
    ordinal: u16,
    amount: f64,
    slot: u16,
}

impl fmt::Debug for ManualGainControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManualGainControl")
            .field("owner", &self.owner())
            .field("amount", &self.amount())
            .finish_non_exhaustive()
    }
}

impl ManualGainControl {
    pub fn owner(&self) -> &str {
        &self.0.owner
    }

    pub fn binding(&self) -> &blue_data::project::LiveMixerGain {
        &self.0.bindings[usize::from(self.0.ordinal)]
    }

    /// Last confirmed scalar, independent of transient writes.
    pub fn amount(&self) -> f64 {
        self.0.amount
    }
}

type DynamicControls = Option<Arc<[DynamicMixerControl]>>;
type RoutingReply = (
    Option<MixerApplied>,
    DynamicControls,
    Vec<ManualGainControl>,
    Option<InsertedGainControl>,
);

enum RouteControl {
    Fixed(u16, MixerRouteControlKind),
    Dynamic(DynamicMixerControl),
    ManualGain(ManualGainControl),
}

enum RoutedMixerEdit {
    Qualified(
        Box<blue_data::project::LiveMixerRoutingCandidate>,
        Option<Arc<crate::PreparedMixerSample>>,
    ),
    #[cfg(all(test, unix))]
    Fixture {
        graph: blue_data::project::LiveMixerRoutingGraph,
        effect: Option<blue_data::project::LiveMixerCandidate>,
    },
}

enum OrchestraEdit {
    Body(Box<blue_data::project::LiveOrchestraPlan>),
    Owner(Box<blue_data::project::LiveOrchestraOwnerChange>),
}

enum SharedOrchestraEdit {
    Move(Box<blue_data::project::SharedOrchestraMove>),
    Body(Box<blue_data::project::SharedLiveOrchestraPlan>),
    Owner(Box<blue_data::project::SharedOrchestraOwnerChange>),
}

type OrchestraStates = Vec<(u32, OrchestraState)>;
type OrchestraReply = SyncSender<Result<(OrchestraApplied, u64), DeliveryError>>;
type Answer = Result<EngineState, EngineError>;
type ClipPoll = (ClipSessionState, Option<DynamicMeters>);
enum Command {
    ObserveAutomated(
        u64,
        Vec<Option<String>>,
        std::time::Instant,
        SyncSender<Option<Vec<Option<f64>>>>,
    ),
    State(Action, SyncSender<Answer>),
    Delivery(Delivery, SyncSender<DeliveryResult>),
    ScheduledState(SyncSender<Result<ScheduledState, EngineError>>),
    PauseScheduled(SyncSender<Result<ScheduledState, EngineError>>),
    ResumeScheduled(SyncSender<Result<ScheduledState, EngineError>>),
    PauseTrackMedia(SyncSender<Result<ScheduledState, EngineError>>),
    ResumeTrackMedia(SyncSender<Result<ScheduledState, EngineError>>),
    SupportsSharedAudition(SyncSender<bool>),
    StartSharedAudition(
        Box<blue_data::project::ScheduledScore>,
        SyncSender<Result<u64, EngineError>>,
    ),
    StopSharedAudition(SyncSender<Result<(), EngineError>>),
    Stock(StockAction, SyncSender<Result<ScheduledState, EngineError>>),
    ClipsState(SyncSender<Result<ClipPoll, EngineError>>),
    Clips(
        ClipAction,
        Option<Arc<ClipSessionState>>,
        SyncSender<Result<ClipTicket, DeliveryError>>,
    ),
    PublishClipsRevision(
        Box<blue_data::project::PreparedClipScore>,
        Option<(f64, f64)>,
        SyncSender<Result<u64, DeliveryError>>,
    ),
    ManagedInput(
        managed_input::Action,
        SyncSender<Result<managed_input::ResultValue, DeliveryError>>,
    ),
    PublishMixer(
        u32,
        Arc<AtomicU32>,
        blue_data::project::LiveMixerCandidate,
        SyncSender<Result<Option<MixerApplied>, DeliveryError>>,
    ),
    ReplaceOrchestra(OrchestraEdit, Arc<AtomicU32>, OrchestraReply),
    SharedOrchestraStates(SyncSender<Result<OrchestraStates, EngineError>>),
    ReplaceSharedOrchestra(SharedOrchestraEdit, Arc<AtomicU32>, OrchestraReply),
    PublishRouting(
        u32,
        Arc<AtomicU32>,
        RoutedMixerEdit,
        SyncSender<Result<RoutingReply, DeliveryError>>,
    ),
    WriteMixerRoutingControl(RouteControl, f64, SyncSender<Result<(), DeliveryError>>),
    PublishScheduled(
        Box<blue_data::project::ScheduledScore>,
        SyncSender<Result<ScheduledApplied, DeliveryError>>,
    ),
}

/// Control target kind for `MIXER_ROUTING_CONTROL` (`0x4c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixerRouteControlKind {
    Send = 0,
    Level = 1,
    Pan = 2,
    Gate = 3,
    SendGate = 4,
}

/// Native proof that a mixer publication completed an audible control block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixerApplied {
    /// The route was confirmed without retrying a rack refused for capacity.
    /// The previous processor owners are still audible in that case.
    pub retained_rack: bool,
    pub revision: u32,
    pub audible_revision: u64,
    pub sample_frame: u64,
    pub order: u32,
}

/// A session is tied to its launch and pass for its whole lifetime. Only a
/// caller still holding authority over this pass should publish its results.
#[derive(Debug)]
pub struct EngineSession {
    pass: Pass,
    launch: String,
    commands: SyncSender<Command>,
    fixed_locks: HashSet<String>,
    automation_channels: HashSet<String>,
    writable_controls: HashSet<String>,
    manual_panners: std::collections::HashMap<String, &'static [f64]>,
    routing_binding: Option<blue_data::project::LiveMixerRoutingBinding>,
    dynamic_controls: DynamicControls,
    manual_gains: Vec<ManualGainControl>,
    inserted_gain: Option<InsertedGainControl>,
    /// Routed Sends take graph snapshots and never a channel write.
    routed_channels: HashSet<String>,
    worker: Option<JoinHandle<Result<(), EngineError>>>,
    dropped: Arc<AtomicBool>,
    // Retain only the launch identity across Clip revisions, including
    // after a successful release of the saved Send to manual control.
    automated_launch: Option<blue_data::project::AutomatedLauncherBinding>,
    latest_clip_poll: Option<Arc<ClipSessionState>>,
}

fn require_current_poll(
    latest: Option<&Arc<ClipSessionState>>,
    observed: &Arc<ClipSessionState>,
) -> Result<(), DeliveryError> {
    if latest.is_some_and(|state| Arc::ptr_eq(state, observed)) {
        Ok(())
    } else {
        Err(DeliveryError::Fenced)
    }
}

const MAX_CHANNELS: usize = 4096;

/// Extra settings are all-or-none. Adding them must never turn an
/// otherwise playable project into an oversized startup catalog.
pub fn supports_ordinary_panners(plan: &blue_data::project::EnginePlan) -> bool {
    let count = plan.ordinary_pan_channels().count();
    count != 0 && plan.controls.len().saturating_add(count) <= MAX_CHANNELS
}

#[test]
fn ordinary_pan_capacity_preserves_the_original_manual_catalog() {
    use blue_data::project::ProjectDocument;
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../fixtures/scheduled-parameter-mixer.blue");
    assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
    let mut plan = doc.to_realtime_engine_plan().unwrap();
    let added = plan.ordinary_pan_channels().count();
    // Two strips, global law and boost. Exercise just the admission
    // arithmetic so this check doesn't allocate thousands of real strips.
    assert_eq!(added, 4);
    let original = plan.controls[0].clone();
    plan.controls.resize(MAX_CHANNELS - added, original.clone());
    assert!(supports_ordinary_panners(&plan));
    plan.controls.push(original);
    assert!(!supports_ordinary_panners(&plan));
    assert_eq!(plan.controls.len(), MAX_CHANNELS - added + 1);
}

#[cfg(test)]
fn test_engine_session(commands: SyncSender<Command>) -> EngineSession {
    EngineSession {
        pass: Pass {
            document: "test".into(),
            revision: 1,
            id: 1,
        },
        launch: String::new(),
        commands,
        fixed_locks: Default::default(),
        automation_channels: Default::default(),
        writable_controls: Default::default(),
        manual_panners: Default::default(),
        routing_binding: None,
        dynamic_controls: None,
        manual_gains: Vec::new(),
        inserted_gain: None,
        routed_channels: Default::default(),
        worker: None,
        dropped: Arc::default(),
        automated_launch: None,
        latest_clip_poll: None,
    }
}

#[test]
fn ordinary_pan_rejects_wrong_domains_and_automation_before_ipc() {
    let xml = include_str!("../../../fixtures/scheduled-parameter-mixer.blue");
    let mut doc = blue_data::project::ProjectDocument::default();
    assert!(doc.load_xml(xml, "pan.blue", "pan").ok);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let (commands, receiver) = std::sync::mpsc::sync_channel(1);
    drop(receiver); // A sent command would return Unresolved, not InvalidInput.
    let mut session = test_engine_session(commands);
    session.writable_controls = plan
        .ordinary_pan_channels()
        .map(|(name, _)| name.to_owned())
        .collect();
    session.bind_panners(&plan);
    for (name, invalid) in [
        ("gk_blue_pan_mode_0", 1.5),
        ("gk_blue_score_pan_law", -4.),
        ("gk_blue_score_pan_boost", 2.),
    ] {
        let entry = || AutomationUpdate {
            channel: name.into(),
            curve: Curve {
                kind: CurveKind::Step,
                resolution: "1".into(),
                points: vec![(0., 0.)],
            },
        };
        for result in [
            session.write_controls(vec![(name.into(), invalid)]),
            session.create_automations(vec![entry()]),
            session.update_automations(vec![entry()]),
            session.delete_automation(name.into()),
        ] {
            assert!(
                matches!(result, Err(DeliveryError::InvalidInput(_))),
                "{name}: {result:?}"
            );
        }
        assert!(session.writable_controls.contains(name));
        assert!(!session.automation_channels.contains(name));
    }
}

impl EngineSession {
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows", test))]
    fn bind_panners(&mut self, plan: &blue_data::project::EnginePlan) {
        self.manual_panners = plan
            .ordinary_pan_domains()
            .map(|(name, values)| (name.to_owned(), values))
            .collect();
    }

    fn reject_pan_automation(&self, channel: &str) -> Result<(), DeliveryError> {
        if self.manual_panners.contains_key(channel) {
            return Err(DeliveryError::InvalidInput(format!(
                "Panner setting {channel} is manual only"
            )));
        }
        Ok(())
    }

    /// A pass ID is supplied by the player. The compiler owns the document
    /// and revision, so callers cannot label an old program with a new pass.
    pub fn start_plan(
        config: EngineConfig,
        plan: &blue_data::project::EnginePlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            let pass = Pass {
                document: plan.document.clone(),
                revision: plan.revision.into(),
                id,
            };
            let gates = plan
                .playback
                .mixer_gate_bindings
                .as_ref()
                .map(GateCatalog::from);
            let program = EngineProgram::try_from(plan)?;
            Self::start_score_worker(config, pass, program, gates, None, plan)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, plan, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    /// Only the ordinary Score and its admitted companions execute the
    /// compiled Score panners. Shared schedules never pass through here.
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    fn start_score_worker(
        config: EngineConfig,
        pass: Pass,
        mut program: EngineProgram,
        gates: Option<GateCatalog>,
        preparation: Option<Preparation>,
        plan: &blue_data::project::EnginePlan,
    ) -> Result<Self, EngineError> {
        let panners = supports_ordinary_panners(plan);
        if panners {
            program
                .channels
                .extend(plan.ordinary_pan_channels().map(|(name, initial)| Control {
                    name: name.into(),
                    initial,
                    manual_locked: false,
                    automation: None,
                }));
        } else if preparation.is_some() && plan.ordinary_pan_channels().next().is_some() {
            // A companion state assumes every compiled setting can be written.
            // Decline before starting a child. Ordinary playback can omit them.
            return Err(EngineError::UnsupportedCapability("Mixer panner capacity"));
        }
        let mut session = Self::start_worker(config, pass, program, gates, preparation)?;
        if panners {
            session.bind_panners(plan);
        }
        Ok(session)
    }

    /// Start an ordinary performance with a qualified live Master Post site.
    /// A capability refusal precedes compilation. Any failure after this
    /// point retires the launch without selecting ordinary playback again.
    pub fn start_live_mixer(
        config: EngineConfig,
        plan: &blue_data::project::EnginePlan,
        startup: &blue_data::project::LiveMixerStartup,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            if !startup.matches_plan(plan) {
                return Err(EngineError::InvalidInput(
                    "Stale compiled live mixer layout".into(),
                ));
            }
            let mut program = EngineProgram::try_from(plan)?;
            let (orchestra, score) = split_csd(&startup.csd_text)?;
            if program.score != score {
                return Err(EngineError::InvalidInput(
                    "Live mixer startup must keep the ordinary Score".into(),
                ));
            }
            program.orchestra = engine_orchestra(plan, orchestra);
            let startup = session::LiveMixerPreparation::new(
                &plan.document,
                plan.revision,
                startup.site_count,
                startup.post_site,
                startup.master_pre_owner().map(str::to_owned),
                startup.initial().clone(),
                startup.cold_delay_layout(),
            )?;
            let gates = plan
                .playback
                .mixer_gate_bindings
                .as_ref()
                .map(GateCatalog::from);
            Self::start_score_worker(
                config,
                Pass {
                    document: plan.document.clone(),
                    revision: plan.revision.into(),
                    id,
                },
                program,
                gates,
                Some(Preparation::LiveMixer(startup)),
                plan,
            )
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, plan, startup, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    /// Start the same ordinary Score and control bindings with a separately
    /// negotiated routing graph. Fallback is safe only on capability refusal.
    pub fn start_live_routing(
        config: EngineConfig,
        plan: &blue_data::project::EnginePlan,
        startup: &blue_data::project::LiveMixerRoutingStartup,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            if !startup.matches_plan(plan) {
                return Err(EngineError::InvalidInput(
                    "Stale compiled mixer routing layout".into(),
                ));
            }
            for manifest in [
                config
                    .project
                    .as_ref()
                    .and_then(|p| p.meter_manifest.as_deref()),
                config.shared_meters.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                let (outputs, _) = observation::meter_manifest(manifest)?;
                if outputs != startup.output_channels() as usize {
                    return Err(EngineError::InvalidInput(
                        "Meter width differs from the compiled Mixer startup".into(),
                    ));
                }
            }
            let mut program = EngineProgram::try_from(plan)?;
            let (orchestra, score) = split_csd(&startup.csd_text)?;
            if program.score != score {
                return Err(EngineError::InvalidInput(
                    "Live routing startup must keep the ordinary Score".into(),
                ));
            }
            program.orchestra = engine_orchestra(plan, orchestra);
            let preparation =
                session::LiveRoutingPreparation::new(&plan.document, plan.revision, startup)?;
            let controls = preparation.controls.clone();
            let mut session = Self::start_score_worker(
                config,
                Pass {
                    document: plan.document.clone(),
                    revision: plan.revision.into(),
                    id,
                },
                program,
                None,
                Some(Preparation::LiveRouting(preparation)),
                plan,
            )?;
            session.bind_routing(plan, startup, controls);
            Ok(session)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, plan, startup, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    #[cfg(all(
        test,
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    fn start(
        config: EngineConfig,
        pass: Pass,
        program: EngineProgram,
    ) -> Result<Self, EngineError> {
        Self::start_worker(config, pass, program, None, None)
    }

    #[cfg(all(test, unix))]
    fn start_with_gates(
        config: EngineConfig,
        pass: Pass,
        program: EngineProgram,
        gates: Option<GateCatalog>,
    ) -> Result<Self, EngineError> {
        Self::start_worker(config, pass, program, gates, None)
    }

    /// Start a qualified shared scheduled Score with an independent session
    /// owner and transport. A failed admission fully retires its child.
    pub fn start_scheduled(
        config: EngineConfig,
        score: &blue_data::project::ScheduledScore,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::start_scheduled_mode(config, score, None, id, true)
    }

    /// A shared scheduled Score whose manual controls and gates this session
    /// writes. `plan` must describe exactly the shared startup's bindings.
    pub fn start_scheduled_with_plan(
        config: EngineConfig,
        score: &blue_data::project::ScheduledScore,
        plan: &blue_data::project::EnginePlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        check_catalog(plan, &score.document, score.revision, &score.startup)?;
        Self::start_scheduled_mode(config, score, Some(plan), id, true)
    }

    /// Prepare managed project input on a shared host without playing Score.
    pub fn prepare_input(
        config: EngineConfig,
        score: &blue_data::project::ScheduledScore,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::prepare_input_with_plan(config, score, None, id)
    }

    /// Prepare managed project input on a shared host with an optional live-only
    /// control and mixer-gate plan.
    pub fn prepare_input_with_plan(
        config: EngineConfig,
        score: &blue_data::project::ScheduledScore,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::start_scheduled_mode(config, score, plan, id, false)
    }

    fn start_scheduled_mode(
        config: EngineConfig,
        score: &blue_data::project::ScheduledScore,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
        play_score: bool,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            check_manual_startup(&score.startup, plan)?;
            let (orchestra, startup_score) = split_csd(&score.startup.csd_text)?;
            let score_profile = Box::new(score.clone());
            let preparation = if play_score {
                Preparation::Scheduled(score_profile)
            } else {
                Preparation::ManagedInput(score_profile)
            };
            let (channels, gates) = shared_catalog(plan);
            Self::start_worker(
                config,
                Pass {
                    document: score.document.clone(),
                    revision: score.revision.into(),
                    id,
                },
                EngineProgram {
                    orchestra: orchestra.to_owned(),
                    score: startup_score.to_owned(),
                    channels,
                },
                gates,
                Some(preparation),
            )
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, score, plan, id, play_score);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    fn bind_routing(
        &mut self,
        plan: &blue_data::project::EnginePlan,
        startup: &blue_data::project::LiveMixerRoutingStartup,
        controls: DynamicControls,
    ) {
        // Routed sends consume graph snapshots, not the ordinary Csound
        // channels. Reject even a mixed batch before writing any fader.
        for control in &plan.controls {
            if startup.owns_send(&control.owner) {
                self.writable_controls.remove(&control.channel);
                self.routed_channels.insert(control.channel.clone());
            }
        }
        self.routing_binding = Some(startup.binding());
        self.dynamic_controls = controls;
    }

    /// Qualify an explicit live Orchestra pass on the existing scheduled Score
    /// transport. An absent native capability permits unchanged Score fallback.
    pub fn start_live_orchestra(
        config: EngineConfig,
        plan: &blue_data::project::LiveOrchestraPlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        if plan.has_live_writer() {
            return Err(EngineError::InvalidInput(
                "This live Orchestra requires its original control catalog".into(),
            ));
        }
        Self::start_live_orchestra_mode(config, plan, None, id)
    }

    /// Install the scheduled voice’s manual Builder control or dry Mixer writer.
    /// Only the plan that qualified this startup can authorize writes.
    pub fn start_live_orchestra_with_plan(
        config: EngineConfig,
        plan: &blue_data::project::LiveOrchestraPlan,
        writer: &blue_data::project::EnginePlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        let score = plan.score();
        check_catalog(writer, &score.document, score.revision, &score.startup)?;
        if !plan.matches_live_writer(writer) {
            return Err(EngineError::InvalidInput(
                "The control writer differs from the live Orchestra startup".into(),
            ));
        }
        Self::start_live_orchestra_mode(config, plan, Some(writer), id)
    }

    fn start_live_orchestra_mode(
        config: EngineConfig,
        plan: &blue_data::project::LiveOrchestraPlan,
        writer: Option<&blue_data::project::EnginePlan>,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            // A layout for a disabled Mixer is inert. The new dry-strip
            // profile cannot also claim a metered shared writer.
            if (plan.has_mixer_writer() && config.shared_meters.is_some())
                || config
                    .project
                    .as_ref()
                    .is_some_and(|output| output.meter_manifest.is_some())
            {
                return Err(EngineError::UnsupportedCapability(
                    "Live Orchestra requires Score playback without meter bindings",
                ));
            }
            check_manual_startup(&plan.score().startup, writer)?;
            let (channels, gates) = shared_catalog(writer);
            // The plan already matched the exact catalog and binding generation.
            // Only its dry Mixer profile carries a source and Master with gates.
            let valid = if plan.has_mixer_writer() {
                gates.is_some() && channels.len() == 2
            } else {
                gates.is_none() && channels.len() == usize::from(writer.is_some())
            };
            if !valid {
                return Err(EngineError::InvalidInput(
                    "Unexpected live Orchestra controls or gates".into(),
                ));
            }
            let csd = plan.startup_csd();
            let (orchestra, score) = split_csd(&csd)?;
            Self::start_worker(
                config,
                Pass {
                    document: plan.score().document.clone(),
                    revision: plan.score().revision.into(),
                    id,
                },
                EngineProgram {
                    orchestra: orchestra.into(),
                    score: score.into(),
                    channels,
                },
                gates,
                Some(Preparation::LiveOrchestra(Box::new(plan.clone()))),
            )
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, plan, writer, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    /// Prepare a complete track-free Csound Score with its original Score
    /// text and a parked shared clock. Play consumes this performer once.
    /// Only pre-publication capability refusal permits ordinary fallback.
    pub fn prepare_stock(
        config: EngineConfig,
        score: &blue_data::project::StockScore,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            let plan = &score.plan;
            if !plan.controls.is_empty()
                || plan.playback.mixer_gate_bindings.is_some()
                || config
                    .project
                    .as_ref()
                    .is_some_and(|output| output.meter_manifest.is_some())
            {
                return Err(EngineError::UnsupportedCapability(
                    "Shared stock Score requires ordinary playback for this project's controls or meters",
                ));
            }
            let program = EngineProgram::try_from(plan)?;
            let preparation = shared::StockPreparation::new(score, &program)?;
            let pass = Pass {
                document: plan.document.clone(),
                revision: plan.revision.into(),
                id,
            };
            Self::start_worker(
                config,
                pass,
                program,
                None,
                Some(Preparation::Stock(preparation)),
            )
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, score, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    /// Launch one scheduled Track performance from a verified private
    /// media snapshot. Only capability refusal before publication can
    /// select the ordinary Score path.
    pub fn start_track_media(
        config: EngineConfig,
        media: &crate::PreparedTrackMedia,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::start_track_media_mode(config, media, None, id)
    }

    /// Track media whose mixer controls and gates this session writes.
    pub fn start_track_media_with_plan(
        config: EngineConfig,
        media: &crate::PreparedTrackMedia,
        plan: &blue_data::project::EnginePlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        let score = &media.score;
        check_catalog(plan, &score.document, score.revision, &score.startup)?;
        Self::start_track_media_mode(config, media, Some(plan), id)
    }

    fn start_track_media_mode(
        config: EngineConfig,
        media: &crate::PreparedTrackMedia,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            let cancelled = config.cancelled.clone();
            let score = &media.score;
            check_manual_startup(&score.startup, plan)?;
            let (orchestra, score_text) = split_csd(&score.startup.csd_text)?;
            let (channels, gates) = shared_catalog(plan);
            Self::start_worker(
                config,
                Pass {
                    document: score.document.clone(),
                    revision: score.revision.into(),
                    id,
                },
                EngineProgram {
                    orchestra: orchestra.to_owned(),
                    score: score_text.to_owned(),
                    channels,
                },
                gates,
                Some(Preparation::TrackMedia(Box::new(media.clone()))),
            )
            .or_else(|error| {
                if matches!(error, EngineError::UnsupportedCapability(_)) {
                    media.verify_fallback(&cancelled)?;
                }
                Err(error)
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, media, plan, id);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    /// Prepare one parked shared launcher with a static compiled graph.
    pub fn prepare_clips(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::prepare_clips_with_loop(config, score, id, None)
    }

    /// Install the Score loop with the graph before any launch can cross it.
    pub fn prepare_clips_with_loop(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        Self::prepare_clips_with_plan(config, score, None, id, loop_range)
    }

    /// The same launcher with the plan's control channels and mixer gates, so
    /// edits reach the running performance.
    pub fn prepare_clips_with_plan(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        Self::open_launcher(config, score, plan, id, loop_range, None, None)
    }

    /// Start one shared launcher with its compiler-owned routing companion.
    /// Only capability refusal before publication permits ordinary fallback.
    pub fn prepare_clips_with_routing(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: &blue_data::project::EnginePlan,
        routing: &blue_data::project::LiveMixerRoutingStartup,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        Self::open_launcher(
            config,
            score,
            Some(plan),
            id,
            loop_range,
            None,
            Some(LauncherRouting {
                routing,
                orchestra: None,
            }),
        )
    }

    /// Admit the original sealed voice and routing image together, before
    /// exposing this launcher to any transport or source commands.
    pub fn prepare_clips_with_orchestra(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: &blue_data::project::EnginePlan,
        routing: &blue_data::project::LiveMixerRoutingStartup,
        orchestra: &blue_data::project::SharedLiveOrchestraPlan,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        if orchestra.revision() != score.revision
            || !orchestra.matches_shared_plan(score, plan, routing)
        {
            return Err(EngineError::InvalidInput(
                "Stale shared Orchestra startup".into(),
            ));
        }
        Self::prepare_clips_with_orchestra_bank(
            config,
            score,
            plan,
            routing,
            &orchestra.bank(),
            id,
            loop_range,
        )
    }

    /// Admit all sealed numeric targets on one launcher and routing image.
    pub fn prepare_clips_with_orchestra_bank(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: &blue_data::project::EnginePlan,
        routing: &blue_data::project::LiveMixerRoutingStartup,
        orchestra: &blue_data::project::SharedOrchestraBank,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        if !orchestra.matches_shared_plan(score, plan, routing) || !orchestra.accepts_events(score)
        {
            return Err(EngineError::InvalidInput(
                "Stale shared Orchestra bank".into(),
            ));
        }
        Self::open_launcher(
            config,
            score,
            Some(plan),
            id,
            loop_range,
            None,
            Some(LauncherRouting {
                routing,
                orchestra: Some(orchestra),
            }),
        )
    }

    /// Install captured audio in a fresh, parked launcher. The launch mode controls repetition.
    pub fn prepare_audio_clip(
        config: EngineConfig,
        media: &crate::PreparedClipMedia,
        id: u64,
    ) -> Result<Self, EngineError> {
        Self::open_launcher(
            config,
            &media.launcher,
            None,
            id,
            None,
            Some(Box::new(media.recording.clone())),
            None,
        )
    }

    fn open_launcher(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
        loop_range: Option<(f64, f64)>,
        media: Option<Box<crate::PreparedTrackMedia>>,
        routing: Option<LauncherRouting<'_>>,
    ) -> Result<Self, EngineError> {
        check_manual_startup(&score.startup, plan)?;
        if score.requires_send_automation()
            || routing
                .as_ref()
                .is_some_and(|r| r.routing.requires_send_automation())
        {
            return Err(EngineError::InvalidInput(AUTOMATED_LAUNCH_ONLY.into()));
        }
        Self::open_launcher_worker(config, score, plan, id, loop_range, media, routing)
    }

    /// Install the sealed project's beat curve before handing out a session
    /// capable of launching voices. Any failure drops and joins this worker.
    /// The caller must still check the project revision before adoption.
    pub fn prepare_automated_launcher(
        config: EngineConfig,
        prepared: &blue_data::project::PreparedAutomatedLauncher,
        id: u64,
        loop_range: Option<(f64, f64)>,
    ) -> Result<Self, EngineError> {
        let cancelled = config.cancelled.clone();
        if cancelled.load(Ordering::Acquire) {
            return Err(EngineError::Cancelled);
        }
        let binding = prepared
            .score()
            .automated_launch()
            .ok_or_else(|| EngineError::InvalidInput(AUTOMATED_LAUNCH_ONLY.into()))?;
        let mut session = Self::open_launcher_worker(
            config,
            prepared.score(),
            Some(prepared.plan()),
            id,
            loop_range,
            None,
            Some(LauncherRouting {
                routing: prepared.routing(),
                orchestra: None,
            }),
        )?
        .install_saved_sends(
            prepared.score().revision,
            prepared.targets(),
            prepared
                .curves()
                .iter()
                .map(|(target, curve)| (target, Curve::projected(curve, "-1")))
                .collect(),
            &cancelled,
        )?;
        if let Some(level) = prepared.score().saved_subchannel_level() {
            // This binding belongs to the shared Score revision, not the
            // independent host automation store. Exclude it from every
            // ordinary write, install, and delete path for this session.
            if !session.writable_controls.remove(&level.channel) {
                return Err(EngineError::Protocol("Missing compiled Subchannel control"));
            }
        }
        session.automated_launch = Some(binding);
        Ok(session)
    }

    fn install_saved_sends(
        mut self,
        revision: u32,
        targets: &[blue_data::project::DynamicMixerTarget],
        curves: Vec<(&blue_data::project::DynamicMixerTarget, Curve)>,
        cancelled: &AtomicBool,
    ) -> Result<Self, EngineError> {
        let controls = self
            .confirmed_dynamic_routes()
            .ok_or(EngineError::Protocol("Missing saved Send receipt"))?;
        // Validate every receipt before installing the first curve. The
        // worker is still private and is retired on any partial failure.
        if curves.is_empty() || controls.iter().map(|send| send.target()).ne(targets) {
            return Err(EngineError::Protocol("Mismatched saved Send receipt"));
        }
        let check_parked = |session: &mut Self| {
            let state = session.clips_state()?;
            if cancelled.load(Ordering::Acquire) {
                return Err(EngineError::Cancelled);
            }
            if state.applied_revision != revision
                || state.transport != ScheduledTransport::Parked
                || state.beat != 0.
                || state.score_participating
                || state.audition_active
                || state
                    .tracks
                    .iter()
                    .any(|t| matches!(t.source, ClipSource::Clip(_)) || t.pending.is_some())
            {
                return Err(EngineError::Protocol(
                    "Expected a parked saved Send launcher",
                ));
            }
            Ok(())
        };
        check_parked(&mut self)?;
        // A manual Pre Send may precede the first assigned writer.
        let mut receipts = controls.iter();
        for (target, curve) in curves {
            let send = receipts
                .find(|send| send.target() == target)
                .ok_or(EngineError::Protocol("Missing assigned Send receipt"))?;
            self.set_dynamic_mixer_automation(send, Some(curve))
                .map_err(|error| match error {
                    DeliveryError::Unresolved(error) => error,
                    DeliveryError::Unsupported => {
                        EngineError::Protocol("The engine cannot automate a saved shared Send")
                    }
                    error => EngineError::Rejected {
                        command: "install saved Send curve",
                        message: error.to_string(),
                    },
                })?;
            check_parked(&mut self)?;
        }
        Ok(self)
    }

    fn open_launcher_worker(
        config: EngineConfig,
        score: &blue_data::project::PreparedClipScore,
        plan: Option<&blue_data::project::EnginePlan>,
        id: u64,
        loop_range: Option<(f64, f64)>,
        media: Option<Box<crate::PreparedTrackMedia>>,
        routing: Option<LauncherRouting<'_>>,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
        {
            check_clips_catalog(score, plan)?;
            let (channels, gates) = shared_catalog(plan);
            let voice = routing.as_ref().and_then(|r| r.orchestra);
            let routing = routing.map(|r| r.routing);
            let (mut orchestra, mut startup_score) = split_csd(&score.startup.csd_text)?;
            let preparation = if let Some(startup) = routing {
                if media.is_some() || !plan.is_some_and(|p| startup.matches_shared_plan(score, p)) {
                    return Err(EngineError::InvalidInput(
                        "Stale shared Mixer routing layout".into(),
                    ));
                }
                if let Some(request) = &config.shared_meters {
                    let (width, keys) = observation::meter_manifest(request)?;
                    if width != 2
                        || !score
                            .startup
                            .meter_binding_map
                            .as_ref()
                            .is_some_and(|layout| {
                                layout.nchnls == 2
                                    && layout.entries.iter().map(|entry| &entry.csd_key).eq(&keys)
                            })
                    {
                        return Err(EngineError::InvalidInput(
                            "Meter request differs from the shared Mixer startup".into(),
                        ));
                    }
                }
                let (companion, events) = split_csd(&startup.csd_text)?;
                if events != startup_score {
                    return Err(EngineError::InvalidInput(
                        "Shared routing changed the startup Score".into(),
                    ));
                }
                orchestra = companion;
                Some(Box::new(session::LiveRoutingPreparation::new(
                    &score.document,
                    score.revision,
                    startup,
                )?))
            } else {
                None
            };
            // The sealed voice program relocates both the Mixer declaration
            // and its always-on Score event after the private voice range.
            let image = voice.map(|plan| plan.startup_csd());
            if let Some(csd) = &image {
                (orchestra, startup_score) = split_csd(csd)?;
            }
            let controls = preparation.as_ref().and_then(|p| p.controls.clone());
            let mut session = Self::start_worker(
                config,
                Pass {
                    document: score.document.clone(),
                    revision: score.revision.into(),
                    id,
                },
                EngineProgram {
                    orchestra: orchestra.into(),
                    score: startup_score.into(),
                    channels,
                },
                // The companion gates inside the confirmed routing graph.
                // Only the fixed launcher compiles the stock gate banks.
                gates.filter(|_| preparation.is_none()),
                Some(Preparation::Clips {
                    score: Box::new(score.clone()),
                    routing: preparation,
                    orchestra: voice.cloned().map(Box::new),
                    media,
                    loop_range,
                }),
            )?;
            if let (Some(startup), Some(plan)) = (routing, plan) {
                session.bind_routing(plan, startup, controls);
            }
            Ok(session)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (config, score, plan, id, loop_range, media, routing);
            Err(EngineError::UnsupportedPlatform)
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    fn start_worker(
        config: EngineConfig,
        pass: Pass,
        program: EngineProgram,
        gates: Option<GateCatalog>,
        preparation: Option<Preparation>,
    ) -> Result<Self, EngineError> {
        let (commands, input) = std::sync::mpsc::sync_channel(0);
        let (report, started) = std::sync::mpsc::sync_channel(1);
        let dropped = Arc::new(AtomicBool::new(false));
        let stop = dropped.clone();
        // Seeded or already-ended curves have no performer slot to reject a
        // manual write. Keep their authored ownership for the entire pass.
        let automation_channels = program
            .channels
            .iter()
            .filter(|c| c.automation.is_some())
            .map(|c| c.name.clone())
            .collect();
        let fixed_locks = program
            .channels
            .iter()
            .filter(|c| c.manual_locked && c.automation.is_none())
            .map(|c| c.name.clone())
            .collect();
        let writable_controls = program
            .channels
            .iter()
            .filter(|c| !c.manual_locked && c.automation.is_none())
            .map(|c| c.name.clone())
            .collect();
        let worker = std::thread::Builder::new()
            .name("blue-engine".into())
            .spawn(move || session::run(config, program, gates, preparation, input, report, stop))
            .map_err(|e| EngineError::Io("Start Blue Engine worker", e))?;
        let mut session = Self {
            pass,
            launch: String::new(),
            commands,
            worker: Some(worker),
            fixed_locks,
            automation_channels,
            writable_controls,
            manual_panners: Default::default(),
            routing_binding: None,
            dynamic_controls: None,
            manual_gains: Vec::new(),
            inserted_gain: None,
            routed_channels: HashSet::new(),
            dropped,
            automated_launch: None,
            latest_clip_poll: None,
        };
        session.launch = session.receive(started)?;
        Ok(session)
    }

    pub fn pass(&self) -> &Pass {
        &self.pass
    }

    pub fn launch_name(&self) -> &str {
        &self.launch
    }

    pub fn state(&mut self) -> Answer {
        self.call(Action::State)
    }

    /// Sample one batch from a confirmed ordinary Project Play pass, in input
    /// order. Supply the last running EngineState's native pass_id. The owning
    /// playback worker coalesces editor demand and discards superseded results.
    /// An unavailable batch returns None. In a successful batch, slots without
    /// installed automation or with possible staged values remain None.
    pub fn observe_automated(
        &mut self,
        native_pass: u64,
        channels: &[String],
    ) -> Option<Vec<Option<f64>>> {
        use std::{sync::mpsc::TrySendError, time::Instant};

        let deadline = Instant::now() + Duration::from_millis(40);
        if native_pass == 0 || channels.is_empty() || channels.len() > MAX_WRITE_CHANNELS {
            return None;
        }
        let mut names = HashSet::new();
        if channels
            .iter()
            .any(|name| name.len() > 63 || !names.insert(name))
        {
            return None;
        }
        let eligible: Vec<_> = channels
            .iter()
            .map(|name| {
                self.automation_channels
                    .contains(name)
                    .then(|| name.clone())
            })
            .collect();
        if eligible.iter().all(Option::is_none) {
            return None;
        }
        // The zero-capacity rendezvous may not yet be listening after State.
        // Full returns the unsent command. Once accepted, never submit again.
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let mut command = Command::ObserveAutomated(native_pass, eligible, deadline, send);
        loop {
            if Instant::now() >= deadline {
                return None;
            }
            match self.commands.try_send(command) {
                Ok(()) => break,
                Err(TrySendError::Disconnected(_)) => return None,
                Err(TrySendError::Full(unsent)) => {
                    command = unsent;
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    std::thread::sleep(remaining.min(Duration::from_millis(1)));
                }
            }
        }
        let values = receive
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()??;
        (Instant::now() < deadline).then_some(values)
    }

    pub fn set_channel(&mut self, name: &str, value: f64) -> Result<(), EngineError> {
        if self.fixed_locks.contains(name) {
            return Err(EngineError::InvalidInput(format!(
                "Control {name} is owned by automation"
            )));
        }
        // Keep the native automation rejection probe. Never expose the
        // unqualified path to arbitrary symbols, gate banks or manual values.
        if !self.automation_channels.contains(name) {
            return Err(EngineError::InvalidInput(
                "Use ordered delivery for compiled manual controls.".into(),
            ));
        }
        self.call(Action::Set(name.into(), value)).map(|_| ())
    }

    /// Deliver one atomic batch of compiled manual channels. Success proves
    /// the complete batch drained in order. The Player owns authored IDs,
    /// ranges, update policies and authority to publish the result.
    pub fn write_controls(&mut self, entries: Vec<(String, f64)>) -> Result<(), DeliveryError> {
        if entries.is_empty() || entries.len() > MAX_WRITE_CHANNELS {
            return Err(DeliveryError::InvalidInput(
                "Expected 1–256 manual channels".into(),
            ));
        }
        let mut names = HashSet::new();
        for (name, value) in &entries {
            if !self.writable_controls.contains(name) {
                return Err(DeliveryError::InvalidInput(format!(
                    "Channel {name} is not a manual binding of this pass"
                )));
            }
            if self
                .manual_panners
                .get(name)
                .is_some_and(|domain| !domain.contains(value))
            {
                return Err(DeliveryError::InvalidInput(format!(
                    "Invalid panner setting for {name}"
                )));
            }
            if !value.is_finite() || !names.insert(name) {
                return Err(DeliveryError::InvalidInput(format!(
                    "Invalid or duplicate manual value for {name}"
                )));
            }
        }
        self.deliver(Delivery::Controls(entries))
    }

    /// Stage a complete compiled mixer gate vector and confirm one bank
    /// switch with the performer's exact applied-token echo.
    pub fn publish_gates(
        &mut self,
        signature: String,
        vector: Vec<u8>,
    ) -> Result<(), DeliveryError> {
        self.deliver(Delivery::Gates(signature, vector))
    }

    /// Replace one or more installed definitions in one transaction. Success
    /// means the engine accepted the definitions on this pass. The performer
    /// observes the new immutable list at a control boundary. Ambiguity
    /// retires the pass before this method returns.
    pub fn update_automations(
        &mut self,
        entries: Vec<AutomationUpdate>,
    ) -> Result<(), DeliveryError> {
        for entry in &entries {
            self.reject_pan_automation(&entry.channel)?;
            if !self.automation_channels.contains(&entry.channel) {
                return Err(DeliveryError::InvalidInput(
                    "Expected a compiled automation of this pass.".into(),
                ));
            }
        }
        self.deliver(Delivery::Automations(entries))
    }

    /// Install definitions for compiled channels of this pass and lock them
    /// against manual writes. Shared sessions have no installable definition.
    pub fn create_automations(
        &mut self,
        entries: Vec<AutomationUpdate>,
    ) -> Result<(), DeliveryError> {
        let channels: Vec<_> = entries.iter().map(|entry| entry.channel.clone()).collect();
        for channel in &channels {
            self.reject_pan_automation(channel)?;
            if !self.writable_controls.contains(channel) && !self.fixed_locks.contains(channel) {
                return Err(DeliveryError::InvalidInput(format!(
                    "Channel {channel} cannot take a new automation on this pass"
                )));
            }
        }
        self.deliver(Delivery::Install(entries))?;
        for channel in channels {
            self.writable_controls.remove(&channel);
            self.fixed_locks.remove(&channel);
            self.automation_channels.insert(channel);
        }
        Ok(())
    }

    /// Hand one compiled channel back to manual writes, deleting its
    /// definition first when one is installed.
    pub fn delete_automation(&mut self, channel: String) -> Result<(), DeliveryError> {
        self.reject_pan_automation(&channel)?;
        if !self.writable_controls.contains(&channel)
            && !self.fixed_locks.contains(&channel)
            && !self.automation_channels.contains(&channel)
        {
            return Err(DeliveryError::InvalidInput(format!(
                "Channel {channel} is not a binding of this pass"
            )));
        }
        self.deliver(Delivery::Remove(channel.clone()))?;
        self.automation_channels.remove(&channel);
        self.fixed_locks.remove(&channel);
        if !self.routed_channels.contains(&channel) {
            self.writable_controls.insert(channel);
        }
        Ok(())
    }

    fn deliver(&mut self, action: Delivery) -> DeliveryResult {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::Delivery(action, send)).is_err() {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    /// Read the shared transport and its applied Score revision.
    pub fn scheduled_state(&mut self) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::ScheduledState(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Pause an active shared scheduled Score run at a control boundary.
    pub fn pause_scheduled(&mut self) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::PauseScheduled(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Resume a paused shared scheduled Score run without restarting voices.
    pub fn resume_scheduled(&mut self) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::ResumeScheduled(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Pause an active prepared Track media run at a control boundary.
    pub fn pause_track_media(&mut self) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::PauseTrackMedia(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Resume a paused prepared Track media run, shifting its terminal frame.
    pub fn resume_track_media(&mut self) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::ResumeTrackMedia(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Report whether this engine session negotiated `runtime-score-shared-audition-v1`.
    pub fn supports_shared_audition(&self) -> Result<bool, EngineError> {
        if self
            .automated_launch
            .as_ref()
            .is_some_and(|pass| pass.has_saved_level())
        {
            return Ok(false);
        }
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::SupportsSharedAudition(send))
            .is_err()
        {
            return Err(EngineError::Worker);
        }
        receive.recv().map_err(|_| EngineError::Worker)
    }

    /// Stage and adopt an in-engine shared audition score on an active Clip session.
    pub fn start_shared_audition(
        &mut self,
        score: &blue_data::project::ScheduledScore,
    ) -> Result<u64, EngineError> {
        if self
            .automated_launch
            .as_ref()
            .is_some_and(|pass| pass.has_saved_level())
        {
            return Err(EngineError::UnsupportedCapability(
                "Shared audition cannot take over an automated Subchannel level",
            ));
        }
        self.latest_clip_poll = None;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::StartSharedAudition(Box::new(score.clone()), send))
            .is_err()
        {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Stop an active in-engine shared audition while keeping Project Audio parked/powered.
    pub fn stop_shared_audition(&mut self) -> Result<(), EngineError> {
        self.latest_clip_poll = None;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::StopSharedAudition(send))
            .is_err()
        {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Publish a candidate derived from this pass's authored startup layout.
    /// A no-op has no boundary receipt. Uncertain results retire the child
    /// before returning so the caller can require explicit replay.
    pub fn publish_mixer(
        &mut self,
        revision: u32,
        candidate: blue_data::project::LiveMixerCandidate,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        self.publish_current_mixer(revision, candidate, Arc::new(AtomicU32::new(revision)))
    }

    /// A newer desired revision during native preparation revokes this
    /// request before publication. The worker still obtains a final receipt.
    pub fn publish_current_mixer(
        &mut self,
        revision: u32,
        candidate: blue_data::project::LiveMixerCandidate,
        desired: Arc<AtomicU32>,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::PublishMixer(revision, desired, candidate, send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    /// Reconcile both the authored route graph and Master Post chain in one
    /// native revision. Only a candidate from this pass's startup can publish.
    pub fn publish_current_routing_and_effect(
        &mut self,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
        desired: Arc<AtomicU32>,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        self.publish_routing_candidate(candidate, None, desired)
    }

    /// Install the first sample reader from an explicitly authorized capture.
    /// The worker validates the request and stages only the captured audio.
    /// The caller owns the project grant and must capture for this pass and
    /// this exact edit. A relative filename alone does not identify a project.
    pub fn publish_current_routing_with_sample(
        &mut self,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
        sample: Arc<crate::PreparedMixerSample>,
        desired: Arc<AtomicU32>,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        self.publish_routing_candidate(candidate, Some(sample), desired)
    }

    fn publish_routing_candidate(
        &mut self,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
        sample: Option<Arc<crate::PreparedMixerSample>>,
        desired: Arc<AtomicU32>,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let binding = self
            .routing_binding
            .as_ref()
            .ok_or(DeliveryError::Unsupported)?;
        if candidate.inserted_gain_control_only() {
            return Err(DeliveryError::InvalidInput(
                "A curve replacement cannot publish Mixer routing.".into(),
            ));
        }
        if !candidate.matches_binding(binding) {
            return Err(DeliveryError::InvalidInput(
                "Live mixer candidate is from another playback compilation".into(),
            ));
        }
        self.deliver_routing(
            candidate.revision(),
            RoutedMixerEdit::Qualified(Box::new(candidate), sample),
            desired,
        )
    }

    /// The last acknowledged dynamic targets, including committed values.
    /// A fixed pass has no such targets. A dynamic pass can start empty.
    pub fn confirmed_dynamic_routes(&self) -> Option<Arc<[DynamicMixerControl]>> {
        self.dynamic_controls.clone()
    }

    /// Refresh after every successful routing or inserted gain update.
    pub fn confirmed_inserted_gain(&self) -> Option<&InsertedGainControl> {
        self.inserted_gain.as_ref()
    }

    /// Replace the existing curve in document order. Acknowledgement confirms
    /// delivery, not the exact audio block of adoption.
    pub fn replace_inserted_gain_curve(
        &mut self,
        current: &InsertedGainControl,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
    ) -> Result<(), DeliveryError> {
        if candidate.inserted_gain_mode_only() || candidate.inserted_gain_amount_only() {
            return Err(DeliveryError::Unsupported);
        }
        self.update_inserted_gain(current, candidate)
    }

    /// Release the confirmed writer to its fixed amount or resume its
    /// retained curve. Both definitions change in the same engine batch.
    pub fn replace_inserted_gain_mode(
        &mut self,
        current: &InsertedGainControl,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
    ) -> Result<(), DeliveryError> {
        if !candidate.inserted_gain_mode_only() {
            return Err(DeliveryError::Unsupported);
        }
        self.update_inserted_gain(current, candidate)
    }

    /// Preview a released Score amount without advancing the project revision.
    /// Pass None to cancel. Only the current receipt can change or cancel it.
    pub fn preview_inserted_gain_amount(
        &mut self,
        current: &InsertedGainControl,
        value: Option<f64>,
    ) -> Result<(), DeliveryError> {
        if !self
            .inserted_gain
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(&c.0, &current.0))
        {
            return Err(DeliveryError::InvalidInput(
                "Stale inserted gain receipt".into(),
            ));
        }
        if current.lane().uses_project_beats() {
            return Err(DeliveryError::Unsupported);
        }
        self.deliver(Delivery::InsertedGainPreview(current.clone(), value))
    }

    /// Commit one fixed amount on the acknowledged released Score writer.
    /// This updates its private automation definition, never a raw port.
    pub fn replace_inserted_gain_amount(
        &mut self,
        current: &InsertedGainControl,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
    ) -> Result<(), DeliveryError> {
        if !candidate.inserted_gain_amount_only() {
            return Err(DeliveryError::Unsupported);
        }
        self.update_inserted_gain(current, candidate)
    }

    fn update_inserted_gain(
        &mut self,
        current: &InsertedGainControl,
        candidate: blue_data::project::LiveMixerRoutingCandidate,
    ) -> Result<(), DeliveryError> {
        if !self
            .inserted_gain
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(&c.0, &current.0))
            || !self
                .routing_binding
                .as_ref()
                .is_some_and(|b| candidate.matches_binding(b))
        {
            return Err(DeliveryError::InvalidInput(
                "Stale inserted gain receipt".into(),
            ));
        }
        let lane = candidate
            .inserted_gain_automation()
            .ok_or(DeliveryError::Unsupported)?;
        if current.lane().uses_project_beats() || lane.uses_project_beats() {
            return Err(DeliveryError::Unsupported);
        }
        let next = InsertedGainControl(Arc::new(lane.clone()));
        self.deliver(Delivery::InsertedGainUpdate(
            current.clone(),
            Box::new(candidate),
            next.clone(),
        ))?;
        self.inserted_gain = Some(next);
        Ok(())
    }

    /// Install or replace a curve on a confirmed route. Shared playback
    /// also accepts a saved Send at its original site when the negotiated
    /// engine supports startup Send automation. Times are elapsed seconds
    /// for ordinary Score and project beats for shared Score and Clips
    /// (Send and Subchannel level only). Curves
    /// start at zero and use continuous resolution ("-1"). None restores the
    /// stored amount. A refused restore keeps the lane locked for retry.
    /// Submit in document order. A handle identifies an endpoint, not an
    /// edit revision. Refresh handles after a routing publication.
    pub fn set_dynamic_mixer_automation(
        &mut self,
        control: &DynamicMixerControl,
        curve: Option<Curve>,
    ) -> Result<(), DeliveryError> {
        self.deliver(Delivery::RouteAutomation(control.clone(), curve))
    }

    /// Preview an acknowledged Send amount, new Subchannel level or Balance.
    /// Restore with the binding's committed amount. Never rebase a stale handle.
    pub fn write_dynamic_mixer_control(
        &mut self,
        control: &DynamicMixerControl,
        value: f64,
    ) -> Result<(), DeliveryError> {
        self.write_route_control(RouteControl::Dynamic(control.clone()), value)
    }

    /// Refresh after every routing publication. A refused proposal leaves
    /// the previous handle available to restore a preview.
    pub fn confirmed_manual_gains(&self) -> &[ManualGainControl] {
        &self.manual_gains
    }

    /// Compatibility accessor for a single enabled manual gain.
    pub fn confirmed_manual_gain(&self) -> Option<ManualGainControl> {
        match self.confirmed_manual_gains() {
            [only] => Some(only.clone()),
            _ => None,
        }
    }

    /// Queue an owner-scoped preview or restore its confirmed amount.
    /// Success means queued. This does not publish a project revision.
    pub fn write_manual_gain(
        &mut self,
        control: &ManualGainControl,
        value: f64,
    ) -> Result<(), DeliveryError> {
        self.write_route_control(RouteControl::ManualGain(control.clone()), value)
    }

    /// Write one transient routed mixer control against the audible revision.
    /// A `StaleBase` reply refreshes routing status and retries once.
    ///
    /// Dynamic routing rejects these token-only writes. A slot may have
    /// acquired a different owner while a preview was queued.
    /// The native engine lets this write replace the Send's automation, so
    /// callers must not use it for an automated Send.
    pub fn write_mixer_routing_control(
        &mut self,
        token: u16,
        kind: MixerRouteControlKind,
        value: f64,
    ) -> Result<(), DeliveryError> {
        self.write_route_control(RouteControl::Fixed(token, kind), value)
    }

    fn write_route_control(
        &mut self,
        control: RouteControl,
        value: f64,
    ) -> Result<(), DeliveryError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::WriteMixerRoutingControl(control, value, send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    fn deliver_routing(
        &mut self,
        revision: u32,
        edit: RoutedMixerEdit,
        desired: Arc<AtomicU32>,
    ) -> Result<Option<MixerApplied>, DeliveryError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::PublishRouting(revision, desired, edit, send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        let (applied, controls, manual_gains, inserted_gain) = result?;
        self.inserted_gain = inserted_gain;
        self.manual_gains = manual_gains;
        self.dynamic_controls = controls;
        Ok(applied)
    }

    /// Publish one verified future note move and wait for its application
    /// record. Uncertainty retires the worker before a replacement can start.
    pub fn publish_scheduled(
        &mut self,
        score: blue_data::project::ScheduledScore,
    ) -> Result<ScheduledApplied, DeliveryError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::PublishScheduled(Box::new(score), send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    /// Audible changes are confirmed by the owned performer. Invalid source
    /// and definitive preparation refusals keep the previous voice sounding.
    pub fn replace_orchestra(
        &mut self,
        candidate: blue_data::project::LiveOrchestraPlan,
    ) -> Result<OrchestraApplied, DeliveryError> {
        let desired = Arc::new(AtomicU32::new(candidate.score().revision));
        self.replace_current_orchestra(candidate, desired)
    }

    /// The caller publishes its desired candidate revision with Release
    /// ordering. An obsolete preparation is cancelled by request identity.
    /// If audio already claimed it, return the actual applied receipt.
    pub fn replace_current_orchestra(
        &mut self,
        candidate: blue_data::project::LiveOrchestraPlan,
        desired: Arc<AtomicU32>,
    ) -> Result<OrchestraApplied, DeliveryError> {
        self.replace_orchestra_with_base(candidate, desired)
            .map(|(receipt, _)| receipt)
    }

    /// Also return the sounding request immediately before the confirmed
    /// change (or during an unchanged Apply). Zero denotes startup. The
    /// performer may have rolled back since the last clock observation.
    pub fn replace_orchestra_with_base(
        &mut self,
        candidate: blue_data::project::LiveOrchestraPlan,
        desired: Arc<AtomicU32>,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        self.orchestra_edit(|reply| {
            Command::ReplaceOrchestra(OrchestraEdit::Body(Box::new(candidate)), desired, reply)
        })
    }

    /// Withdraw or restore the original assignment for future onsets. The
    /// second result is the last confirmed body request, not the owner receipt.
    pub fn set_current_orchestra_owner(
        &mut self,
        change: blue_data::project::LiveOrchestraOwnerChange,
        desired: Arc<AtomicU32>,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        self.orchestra_edit(|reply| {
            Command::ReplaceOrchestra(OrchestraEdit::Owner(Box::new(change)), desired, reply)
        })
    }

    /// Observe acknowledged body and initialization rollback independently
    /// of the launcher poll, without consuming its transport records.
    pub fn shared_orchestra_state(&mut self) -> Result<OrchestraState, EngineError> {
        match self.shared_orchestra_states()?.as_slice() {
            [(_, state)] => Ok(*state),
            _ => Err(EngineError::UnsupportedCapability(
                "Select a shared Orchestra target",
            )),
        }
    }

    /// Observe one public instrument number without changing the selected editor.
    pub fn shared_orchestra_voice_state(
        &mut self,
        target: u32,
    ) -> Result<OrchestraState, EngineError> {
        self.shared_orchestra_states()?
            .into_iter()
            .find_map(|(number, state)| (target == number).then_some(state))
            .ok_or_else(|| EngineError::InvalidInput("Unknown shared Orchestra target".into()))
    }

    /// One synchronized snapshot in ascending instrument order. Revision
    /// belongs to the bank, while source and rollback belong to each target.
    pub fn shared_orchestra_states(&mut self) -> Result<Vec<(u32, OrchestraState)>, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::SharedOrchestraStates(send))
            .is_err()
        {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Explicit Apply on the admitted launcher. Return the acknowledged
    /// result and its sounding predecessor just like the scheduled path.
    pub fn replace_shared_orchestra(
        &mut self,
        candidate: blue_data::project::SharedLiveOrchestraPlan,
        desired: Arc<AtomicU32>,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        self.latest_clip_poll = None;
        self.orchestra_edit(|reply| {
            Command::ReplaceSharedOrchestra(
                SharedOrchestraEdit::Body(Box::new(candidate)),
                desired,
                reply,
            )
        })
    }

    /// Move one active assignment between its original and reserved numbers.
    /// Return the confirmed source request independently of dispatch changes.
    pub fn move_shared_orchestra(
        &mut self,
        change: blue_data::project::SharedOrchestraMove,
        desired: Arc<AtomicU32>,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        self.latest_clip_poll = None;
        self.orchestra_edit(|reply| {
            Command::ReplaceSharedOrchestra(
                SharedOrchestraEdit::Move(Box::new(change)),
                desired,
                reply,
            )
        })
    }

    /// Withdraw or restore exactly one admitted shared assignment. The
    /// returned body request is independent of this dispatch change.
    pub fn set_shared_orchestra_owner(
        &mut self,
        change: blue_data::project::SharedOrchestraOwnerChange,
        desired: Arc<AtomicU32>,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        self.latest_clip_poll = None;
        self.orchestra_edit(|reply| {
            Command::ReplaceSharedOrchestra(
                SharedOrchestraEdit::Owner(Box::new(change)),
                desired,
                reply,
            )
        })
    }

    fn orchestra_edit(
        &mut self,
        command: impl FnOnce(OrchestraReply) -> Command,
    ) -> Result<(OrchestraApplied, u64), DeliveryError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(command(send)).is_err() {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    /// Observe the owned native stock Score clock and applied revision.
    pub fn stock_state(&mut self) -> Result<ScheduledState, EngineError> {
        self.stock(StockAction::State)
    }

    /// Start the parked Score once. Replay requires a fresh performer.
    pub fn play_stock(&mut self) -> Result<ScheduledState, EngineError> {
        self.stock(StockAction::Play)
    }

    /// Freeze Score time and preserve current Csound instrument state.
    pub fn pause_stock(&mut self) -> Result<ScheduledState, EngineError> {
        self.stock(StockAction::Pause)
    }

    /// Continue the paused Score without restarting its instruments.
    pub fn resume_stock(&mut self) -> Result<ScheduledState, EngineError> {
        self.stock(StockAction::Resume)
    }

    fn stock(&mut self, action: StockAction) -> Result<ScheduledState, EngineError> {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::Stock(action, send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Immutable authority for a single observed command. Retaining the
    /// allocation here prevents modification, forgery or cross-session reuse.
    pub fn observe_clips(&mut self) -> Result<Arc<ClipSessionState>, EngineError> {
        self.observe_clips_with_meters().map(|(state, _)| state)
    }

    /// The same immutable command authority and any new Subchannel readings
    /// from that very poll. No second observation may overtake the snapshot.
    pub fn observe_clips_with_meters(
        &mut self,
    ) -> Result<(Arc<ClipSessionState>, Option<DynamicMeters>), EngineError> {
        let (state, returns) = self.poll_clips()?;
        let state = Arc::new(state);
        self.latest_clip_poll = Some(state.clone());
        Ok((state, returns))
    }

    /// Read the launcher clock, authoritative Track sources and new effects.
    pub fn clips_state(&mut self) -> Result<ClipSessionState, EngineError> {
        self.poll_clips().map(|(state, _)| state)
    }

    fn poll_clips(&mut self) -> Result<ClipPoll, EngineError> {
        self.latest_clip_poll = None;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::ClipsState(send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    /// Publish a later revision of the running launcher graph without stopping
    /// playback. Rejected and limit-exceeded replies leave the previous
    /// revision playing; uncertain replies read back engine state before
    /// returning or sending anything else.
    pub fn publish_clips_revision(
        &mut self,
        score: blue_data::project::PreparedClipScore,
        loop_range: Option<(f64, f64)>,
    ) -> Result<u64, DeliveryError> {
        // A refresh changes Clip events on the admitted performer. Its
        // compiler graph and startup text may have been shed by the UI.
        let compatible = match &self.automated_launch {
            Some(binding) => {
                score.automated_launch().as_ref() == Some(binding)
                    && score.document == self.pass.document
                    && u64::from(score.revision) == self.pass.revision
            }
            None => !score.requires_send_automation(),
        };
        if !compatible {
            return Err(DeliveryError::InvalidInput(
                "The Clip update belongs to a different saved Send launch.".into(),
            ));
        }
        self.latest_clip_poll = None;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::PublishClipsRevision(
                Box::new(score),
                loop_range,
                send,
            ))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        let result = self.receive(receive).map_err(DeliveryError::Unresolved)?;
        if matches!(result, Err(DeliveryError::Unresolved(_))) {
            let _ = self.join();
        }
        result
    }

    /// Reserve a group at the next eligible native boundary. A ready group
    /// can take effect immediately. Await native evidence before showing it
    /// as sounding. An unready reservation requires a later Ready command.
    pub fn reserve_clips(
        &mut self,
        launches: &[ClipLaunch],
        grid: ClipGrid,
        ready: bool,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Reserve(
            launches
                .iter()
                .map(|launch| ClipChange {
                    track_key: launch.track_key,
                    source: ClipSource::Clip(launch.instance_id),
                    entry: launch.entry,
                })
                .collect(),
            grid,
            ready,
        ))
    }

    /// Reserve an atomic scene of Clip launches and scoped Track stops.
    pub fn reserve_clip_changes(
        &mut self,
        changes: &[ClipChange],
        grid: ClipGrid,
        ready: bool,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Reserve(changes.to_vec(), grid, ready))
    }

    /// Submit from the launcher's most recent poll of this session. Compare
    /// affected Tracks again on the host before sending the prepared scene.
    pub fn reserve_observed_clip_changes(
        &mut self,
        changes: Vec<ClipChange>,
        grid: ClipGrid,
        observed: Arc<ClipSessionState>,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips_from(ClipAction::Reserve(changes, grid, true), Some(observed))
    }

    /// Stop only the activation observed in the launcher's latest session poll.
    pub fn stop_observed_clip(
        &mut self,
        track: u32,
        instance: u64,
        observed: Arc<ClipSessionState>,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips_from(ClipAction::StopClip { track, instance }, Some(observed))
    }

    pub fn ready_clips(&mut self, ticket: &ClipTicket) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Ready(*ticket))
    }

    pub fn cancel_clips(&mut self, ticket: &ClipTicket) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Cancel(*ticket, None))
    }

    pub fn cancel_clip_track(
        &mut self,
        ticket: &ClipTicket,
        track: u32,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Cancel(*ticket, Some(track)))
    }

    pub fn stop_clip(&mut self, track: u32, instance: u64) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::StopClip { track, instance })
    }

    pub fn stop_all_clips(&mut self, grid: ClipGrid) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::StopAll(grid))
    }

    /// Play the prepared Score from rest, or join a running launcher at
    /// its current position without changing its established Clip sources.
    pub fn play_shared_score(&mut self) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::PlayScore)
    }

    /// Park a running Score and Clips transport while retaining its engine.
    /// The caller supplies the native run token it observed before requesting Stop.
    pub fn park_shared_score(&mut self, expected_run: u64) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Park(expected_run))
    }

    /// Pause sequenced Score and Clips at a shared boundary in the observed run.
    pub fn pause_shared_score(&mut self, expected_run: u64) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Pause(expected_run))
    }

    /// Resume the paused shared transport in the same observed run.
    pub fn resume_shared_score(&mut self, expected_run: u64) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Resume(expected_run))
    }

    /// Return these Tracks to the participating Score at one shared boundary.
    pub fn return_tracks(
        &mut self,
        tracks: &[u32],
        grid: ClipGrid,
    ) -> Result<ClipTicket, DeliveryError> {
        let changes = tracks
            .iter()
            .map(|&track_key| ClipChange {
                track_key,
                source: ClipSource::Score,
                entry: ClipEntry::FromStart,
            })
            .collect::<Vec<_>>();
        self.reserve_clip_changes(&changes, grid, true)
    }

    /// Seek the participating Score without moving the sounding Clip phases
    /// or clearing the captured render range.
    pub fn seek_shared_score(&mut self, beat: f64) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::Seek(beat))
    }

    pub fn set_shared_loop(
        &mut self,
        range: Option<(f64, f64)>,
    ) -> Result<ClipTicket, DeliveryError> {
        self.clips(ClipAction::SetLoop(range))
    }

    fn clips(&mut self, action: ClipAction) -> Result<ClipTicket, DeliveryError> {
        self.clips_from(action, None)
    }

    fn clips_from(
        &mut self,
        action: ClipAction,
        observed: Option<Arc<ClipSessionState>>,
    ) -> Result<ClipTicket, DeliveryError> {
        if let Some(state) = &observed {
            require_current_poll(self.latest_clip_poll.as_ref(), state)?;
        }
        self.latest_clip_poll = None;
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self
            .commands
            .send(Command::Clips(action, observed, send))
            .is_err()
        {
            return Err(DeliveryError::Unresolved(
                self.join().err().unwrap_or(EngineError::Worker),
            ));
        }
        self.receive(receive).map_err(DeliveryError::Unresolved)?
    }

    pub fn wait_for_completion(&mut self, timeout: Duration) -> Answer {
        self.call(Action::Wait(timeout))
    }

    pub fn stop(mut self) -> Result<(), EngineError> {
        self.call(Action::Stop)?;
        self.join()
    }

    /// Ask the sounding pass to compile `replacement`. It reports through the
    /// engine output, as `MachineApplyReport` reads it. A refusal leaves the
    /// pass as it was.
    pub fn replace_instruments(
        &mut self,
        replacement: blue_data::project::MachineReplacement,
    ) -> Result<(), EngineError> {
        self.call(Action::Replace(Box::new(replacement)))
            .map(|_| ())
    }

    fn call(&mut self, action: Action) -> Answer {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send(Command::State(action, send)).is_err() {
            return Err(self.join().err().unwrap_or(EngineError::Worker));
        }
        self.receive(receive)?
    }

    fn receive<T>(&mut self, receive: Receiver<T>) -> Result<T, EngineError> {
        receive
            .recv()
            .map_err(|_| self.join().err().unwrap_or(EngineError::Worker))
    }

    fn join(&mut self) -> Result<(), EngineError> {
        self.dynamic_controls = None;
        self.manual_gains.clear();
        self.inserted_gain = None;
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| EngineError::Worker)??;
        }
        Ok(())
    }
}

impl Drop for EngineSession {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
        let _ = self.join();
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn checked_deadline(timeout: Duration) -> Result<std::time::Instant, EngineError> {
    std::time::Instant::now()
        .checked_add(timeout)
        .filter(|_| !timeout.is_zero())
        .ok_or_else(|| EngineError::InvalidInput("expected a positive timeout".into()))
}
