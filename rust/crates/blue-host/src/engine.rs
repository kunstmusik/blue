//! Private ordinary Blue Engine session. The worker is the only
//! owner of the child and its non-reconnecting IPC sockets. One handle has
//! one launch and one pass. Drop cancels and joins the worker.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
mod observation;
#[cfg(any(target_os = "macos", target_os = "linux", test))]
mod protocol;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod zmq;

use std::{
    fmt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::Duration,
};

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

#[derive(Debug)]
pub struct EngineConfig {
    /// Explicit desktop playback. Proof sessions default to the null backend.
    pub project: Option<ProjectOutput>,
    pub executable: PathBuf,
    /// Explicit path to the separately supplied libzmq 4.3.5 shared library.
    pub zmq_library: PathBuf,
    pub csound_library: Option<PathBuf>,
    pub capture_path: Option<PathBuf>,
    /// Keep the null backend clock during an interactive capture.
    pub paced_capture: bool,
    pub working_directory: Option<PathBuf>,
    pub startup_timeout: Duration,
    pub request_timeout: Duration,
    /// A superseded pass can be invalidated even while start is blocking.
    pub cancelled: Arc<AtomicBool>,
}

impl EngineConfig {
    pub fn new(executable: PathBuf, zmq_library: PathBuf) -> Self {
        Self {
            project: None,
            executable,
            zmq_library,
            csound_library: None,
            capture_path: None,
            paced_capture: false,
            working_directory: None,
            startup_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(2),
            cancelled: Arc::default(),
        }
    }
}

/// Project playback is qualified before the first block. A requested meter
/// layout is part of admission, so a new pass cannot inherit stale meters.
#[derive(Debug, Default)]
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

impl TryFrom<&blue_data::project::EnginePlan> for EngineProgram {
    type Error = EngineError;
    fn try_from(plan: &blue_data::project::EnginePlan) -> Result<Self, Self::Error> {
        use blue_data::project::EngineCurve;
        // Accept only the compiler's ordinary envelope. Do not split arbitrary
        // project text, raw CSD, or a second embedded orchestra.
        let csd = &plan.playback.csd_text;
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
        Ok(EngineProgram {
            orchestra: orchestra.to_owned(),
            score: score.to_owned(),
            channels: plan
                .controls
                .iter()
                .map(|p| Control {
                    name: p.channel.clone(),
                    initial: p.value,
                    manual_locked: p.manual_locked,
                    automation: p.automation.as_ref().map(|a| Curve {
                        kind: match a.curve {
                            EngineCurve::Linear => CurveKind::Linear,
                            EngineCurve::Exponential => CurveKind::Exponential,
                            EngineCurve::Step => CurveKind::Step,
                        },
                        resolution: p.resolution.clone(),
                        points: a.points.clone(),
                    }),
                })
                .collect(),
        })
    }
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
    /// A complete reply retired the optional meter reader for this pass.
    pub meters_unavailable: bool,
    /// Bounded new diagnostic bytes received since the previous state poll.
    pub output: Vec<u8>,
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
    Exited {
        status: std::process::ExitStatus,
        output: String,
    },
    Worker,
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedCapability(reason) => write!(f, "Blue Engine: {reason}"),
            Self::UnsupportedPlatform => write!(f, "Blue Engine IPC requires macOS or Linux"),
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
            Self::Performance(message) => write!(f, "Blue Engine performance failed: {message}"),
            Self::Exited { status, output } => write!(f, "Blue Engine exited ({status}): {output}"),
            Self::Worker => write!(f, "Blue Engine worker closed"),
        }
    }
}

impl std::error::Error for EngineError {}

enum Action {
    State,
    Set(String, f64),
    Wait(Duration),
    Stop,
}

type Answer = Result<EngineState, EngineError>;
type Command = (Action, SyncSender<Answer>);

/// A session is tied to its launch and pass for its whole lifetime. Only a
/// caller still holding authority over this pass should publish its results.
#[derive(Debug)]
pub struct EngineSession {
    pass: Pass,
    launch: String,
    commands: SyncSender<Command>,
    fixed_locks: std::collections::HashSet<String>,
    worker: Option<JoinHandle<Result<(), EngineError>>>,
    dropped: Arc<AtomicBool>,
}

impl EngineSession {
    /// A pass ID is supplied by the player. The compiler owns the document
    /// and revision, so callers cannot label an old program with a new pass.
    pub fn start_plan(
        config: EngineConfig,
        plan: &blue_data::project::EnginePlan,
        id: u64,
    ) -> Result<Self, EngineError> {
        let pass = Pass {
            document: plan.document.clone(),
            revision: plan.revision.into(),
            id,
        };
        Self::start(config, pass, EngineProgram::try_from(plan)?)
    }

    fn start(
        config: EngineConfig,
        pass: Pass,
        program: EngineProgram,
    ) -> Result<Self, EngineError> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let (commands, input) = std::sync::mpsc::sync_channel(0);
            let (report, started) = std::sync::mpsc::sync_channel(1);
            let dropped = Arc::new(AtomicBool::new(false));
            let stop = dropped.clone();
            // Seeded or already-ended curves have no performer slot to reject a
            // manual write. Keep their authored ownership for the entire pass.
            let fixed_locks = program
                .channels
                .iter()
                .filter(|c| c.manual_locked && c.automation.is_none())
                .map(|c| c.name.clone())
                .collect();
            let worker = std::thread::Builder::new()
                .name("blue-engine".into())
                .spawn(move || unix::run(config, program, input, report, stop))
                .map_err(|e| EngineError::Io("Start Blue Engine worker", e))?;
            let mut session = Self {
                pass,
                launch: String::new(),
                commands,
                worker: Some(worker),
                fixed_locks,
                dropped,
            };
            session.launch = session.receive(started)?;
            Ok(session)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = (config, pass, program);
            Err(EngineError::UnsupportedPlatform)
        }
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

    pub fn set_channel(&mut self, name: &str, value: f64) -> Result<(), EngineError> {
        if self.fixed_locks.contains(name) {
            return Err(EngineError::InvalidInput(format!(
                "Control {name} is owned by automation"
            )));
        }
        self.call(Action::Set(name.into(), value)).map(|_| ())
    }

    pub fn wait_for_completion(&mut self, timeout: Duration) -> Answer {
        self.call(Action::Wait(timeout))
    }

    pub fn stop(mut self) -> Result<(), EngineError> {
        self.call(Action::Stop)?;
        self.join()
    }

    fn call(&mut self, action: Action) -> Answer {
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        if self.commands.send((action, send)).is_err() {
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

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn checked_deadline(timeout: Duration) -> Result<std::time::Instant, EngineError> {
    std::time::Instant::now()
        .checked_add(timeout)
        .filter(|_| !timeout.is_zero())
        .ok_or_else(|| EngineError::InvalidInput("expected a positive timeout".into()))
}
