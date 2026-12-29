//! A project run owns one cancellation token, one committed plan and one
//! worker. A loop opens a new private engine pass from that same plan.
use super::compiled::Compiled;
use super::runtime::Runtime;
use super::*;
use crate::project::SharedScore;
pub(super) mod launcher;
mod scheduled;
mod stock;
mod track_media;
use blue_data::project::{EngineLiveState, EnginePlan, LiveOrchestraPlan, ScheduledScore};
use blue_host::engine::{
    EngineConfig, EngineError, EngineSession, Lifecycle, ProjectOutput, StopReason,
};
pub(crate) use scheduled::OrchestraApplyStatus;
use scheduled::Schedule;

struct AuditionClock {
    transport: blue_data::project::Transport,
    targets: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OrdinaryPauseCommand {
    Pause,
    Resume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OrdinaryPauseState {
    pub(crate) run: u64,
    pub(crate) available: bool,
    pub(crate) paused: bool,
    pub(crate) pending: Option<OrdinaryPauseCommand>,
}

pub(super) struct PauseHandle {
    requests: std::sync::mpsc::SyncSender<OrdinaryPauseCommand>,
    published: Arc<Mutex<OrdinaryPauseState>>,
    latest: OrdinaryPauseState,
}

pub(super) type PauseEndpoint = (
    std::sync::mpsc::Receiver<OrdinaryPauseCommand>,
    Arc<Mutex<OrdinaryPauseState>>,
);

fn pause_channel(run: u64) -> (PauseHandle, PauseEndpoint) {
    let initial = OrdinaryPauseState {
        run,
        available: false,
        paused: false,
        pending: None,
    };
    let published = Arc::new(Mutex::new(initial));
    let (requests, receiver) = std::sync::mpsc::sync_channel(4);
    (
        PauseHandle {
            requests,
            published: published.clone(),
            latest: initial,
        },
        (receiver, published),
    )
}

fn set_pause_available(published: &Mutex<OrdinaryPauseState>, available: bool) {
    if let Ok(mut state) = published.lock() {
        state.available = available;
        if !available {
            state.paused = false;
            state.pending = None;
        }
    }
}

fn finish_pause_state(published: &Mutex<OrdinaryPauseState>, paused: bool) {
    if let Ok(mut state) = published.lock() {
        state.paused = paused;
        state.pending = None;
    }
}

pub(super) struct Run {
    audition: Option<AuditionClock>,
    schedule: Option<Schedule>,
    launcher: Option<launcher::Handle>,
    pause: Option<PauseHandle>,
    cancelled: Arc<AtomicBool>,
    pub(super) current: Arc<Mutex<Observation>>,
    worker: Option<thread::JoinHandle<Result<(), String>>>,
    pub(super) latest: Observation,
}

impl Run {
    /// Cancellation and worker exit can both precede the next UI poll.
    pub(super) fn accepts_publication(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
            && !self
                .worker
                .as_ref()
                .is_some_and(thread::JoinHandle::is_finished)
    }

    /// Identifies this run, and is set when it is stopped.
    pub(super) fn token(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }
}

/// The meter state one run publishes. A launcher session stays alive between
/// Score stints, where it shows no readings.
#[derive(Clone, Default)]
pub(super) enum Metering {
    /// Enabled meters have no stream for this run.
    #[default]
    Unmetered,
    /// A metered session is alive with nothing to report.
    Idle,
    Active(MeterPass),
}

impl Metering {
    fn active(pass: Option<MeterPass>) -> Self {
        pass.map_or(Self::Unmetered, Self::Active)
    }
}

#[derive(Clone, Default)]
pub(super) struct Observation {
    epoch: u64,
    pub(super) elapsed: Option<f64>,
    pub(super) meters: Metering,
}

/// Where a shared worker reports while it owns a run.
pub(super) struct Reporting<'a> {
    pub pause: Option<&'a PauseEndpoint>,
    pub current: &'a Mutex<Observation>,
    pub meters: Option<&'a MeterPass>,
    pub log: &'a Log,
    pub plan: &'a EnginePlan,
    pub queue: &'a live::Queue,
}

impl Reporting<'_> {
    fn check_health(&self) -> Result<(), String> {
        self.queue.check()?;
        if self.current.is_poisoned() || self.pause.is_some_and(|(_, state)| state.is_poisoned()) {
            return Err(self.queue.fail());
        }
        Ok(())
    }

    fn next_pause(
        &self,
        requests: &std::sync::mpsc::Receiver<OrdinaryPauseCommand>,
    ) -> Result<Option<OrdinaryPauseCommand>, String> {
        self.check_health()?;
        Ok(requests.try_recv().ok())
    }

    /// Deliver the committed edits and previews queued for this shared pass.
    pub fn flush_edits(
        &self,
        delivery: &mut live::Delivery,
        session: &mut EngineSession,
    ) -> Result<(), String> {
        self.check_health()?;
        delivery
            .flush(self.plan, self.queue, session, self.log)
            .map_err(|e| {
                format!(
                    "Live edit could not be confirmed. Play again to hear committed values. {e}"
                )
            })
    }

    pub fn publish_meters(
        &self,
        meters: Option<blue_host::engine::MeterWindow>,
        unavailable: bool,
    ) {
        if let Some(pass) = self.meters {
            publish_meters(pass, meters.as_ref(), unavailable, self.log);
        }
    }
}

/// Hand one shared observation's readings to a pass the way the ordinary
/// loop does. A defect retires the pass until a later valid window, and a
/// refused window is reported once it is logged.
pub(super) fn publish_meters(
    pass: &MeterPass,
    window: Option<&blue_host::engine::MeterWindow>,
    unavailable: bool,
    log: &Log,
) {
    if unavailable {
        pass.invalidate();
    }
    if let Some(window) = window
        && let Err(reason) = pass.publish(window)
    {
        pass.invalidate();
        capture(reason.as_bytes(), log.clone());
    }
}

impl Run {
    // Read the entire observation or discard the run. A poisoned snapshot
    // cannot supply elapsed time, a live epoch or pause authority.
    fn observe(&mut self) -> Result<(), String> {
        let current = self
            .current
            .lock()
            .map_err(|_| "Playback observation failed.")?
            .clone();
        if let Some(schedule) = &self.schedule {
            schedule.check_health()?;
        }
        if let Some(pause) = &mut self.pause {
            pause.latest = *pause
                .published
                .lock()
                .map_err(|_| "Playback transport observation failed.")?;
        }
        if let Some(launcher) = &mut self.launcher {
            launcher.check_health()?;
            launcher.refresh();
            launcher.check_health()?;
        }
        self.latest = current;
        Ok(())
    }

    /// Follow several revisions at once.
    pub(super) fn catch_up(
        &self,
        doc: &blue_data::project::ProjectDocument,
        kind: blue_data::project::LiveEdit,
    ) {
        if let Some(schedule) = &self.schedule {
            schedule.catch_up(doc, kind);
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(schedule) = &self.schedule {
            schedule.cancel_publications();
        }
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
        // Never wait for a transport timeout on the UI thread. The worker
        // holds generation until its private engine has been reaped.
    }
}

enum SharedRequest {
    Scheduled(ScheduledScore, Schedule, Option<Box<LiveOrchestraPlan>>),
    Stock(blue_data::project::StockScore),
    TrackMedia(blue_host::PreparedTrackMedia),
}

impl SharedRequest {
    fn label(&self) -> &'static str {
        match self {
            Self::Scheduled(..) => "Scheduled Score",
            Self::Stock(_) => "Shared stock Score",
            Self::TrackMedia(_) => "Scheduled Track media",
        }
    }
}

struct Request {
    runtime: Runtime,
    shared: Option<SharedRequest>,
    mixer: Option<MixerStartup>,
    sample_audio: Option<blue_host::Options>,
    /// The shared pass installs the plan's catalog and writes `queue`.
    shared_writer: bool,
    queue: live::Queue,
    plan: Arc<EnginePlan>,
    directory: Option<PathBuf>,
    looping: bool,
    meters: Option<MeterPass>,
    log: Log,
    #[cfg(test)]
    capture_path: Option<PathBuf>,
}

const WINDOWS_ZMQ_LIBRARIES: &[&str] = &[
    "libzmq.dll",
    "libzmq-mt-4_3_5.dll",
    "libzmq-v143-mt-4_3_5.dll",
    "zmq.dll",
];

fn find_windows_zmq_library(exe_dir: Option<&Path>, engine_dir: Option<&Path>) -> Option<PathBuf> {
    [exe_dir, engine_dir]
        .into_iter()
        .flatten()
        .flat_map(|dir| WINDOWS_ZMQ_LIBRARIES.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

fn packaged_zmq(exe: &Path, os: &str) -> Option<PathBuf> {
    let name = match os {
        "macos" => "libzmq.5.dylib",
        "linux" => "libzmq.so.5",
        _ => return None,
    };
    let sibling = exe.with_file_name(name);
    sibling.is_file().then_some(sibling)
}

pub(crate) fn library(engine: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = env::var_os("BLUE_ZMQ_LIBRARY") {
        let path = PathBuf::from(path);
        return path
            .is_absolute()
            .then_some(path)
            .ok_or("BLUE_ZMQ_LIBRARY must be an absolute path.".into());
    }
    if cfg!(target_os = "windows") {
        let exe = env::current_exe().ok();
        let exe_dir = exe.as_deref().and_then(Path::parent);
        let engine_dir = engine.and_then(Path::parent);
        return find_windows_zmq_library(exe_dir, engine_dir).ok_or(
            "Set BLUE_ZMQ_LIBRARY to the absolute path of libzmq 4.3.5 for project playback."
                .into(),
        );
    }
    if let Ok(exe) = env::current_exe()
        && let Some(path) = packaged_zmq(&exe, env::consts::OS)
    {
        return Ok(path);
    }
    let paths: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/opt/homebrew/opt/zeromq/lib/libzmq.5.dylib",
            "/usr/local/opt/zeromq/lib/libzmq.5.dylib",
        ]
    } else if cfg!(target_os = "linux") {
        &[
            "/usr/lib/x86_64-linux-gnu/libzmq.so.5",
            "/usr/lib/aarch64-linux-gnu/libzmq.so.5",
            "/usr/lib64/libzmq.so.5",
            "/usr/lib/libzmq.so.5",
        ]
    } else {
        &[]
    };
    paths.iter().map(PathBuf::from).find(|p| p.is_file()).ok_or(
        "Set BLUE_ZMQ_LIBRARY to the absolute path of libzmq 4.3.5 for project playback.".into(),
    )
}

struct Endpoint {
    startup: Option<Arc<blue_host::engine::StartupRecovery>>,
    engine: PathBuf,
    zmq: PathBuf,
    csound_library: Option<PathBuf>,
    realtime_output: blue_host::engine::audio_io::RealtimeOutput,
}

impl Endpoint {
    fn open(runtime: &Runtime, cancelled: &Arc<AtomicBool>, capture: bool) -> Result<Self, String> {
        let discover = || {
            Self::discover(
                cfg!(any(
                    target_os = "macos",
                    target_os = "linux",
                    target_os = "windows"
                )),
                || {
                    let (engine, csound_library) = runtime.resolve()?;
                    #[cfg(test)]
                    if !capture {
                        return Err(
                            "Refusing to open a real audio device in a test without capture_path."
                                .into(),
                        );
                    }
                    let zmq = library(Some(&engine))?;
                    Ok(Self {
                        engine,
                        zmq,
                        csound_library,
                        startup: runtime.startup.clone(),
                        realtime_output: runtime.output.clone(),
                    })
                },
            )
        };
        let endpoint = match discover() {
            Err(_)
                if runtime.startup.as_ref().is_some_and(|startup| {
                    startup.retry(blue_host::engine::StartupFailure::Configuration, cancelled)
                }) && !cancelled.load(Ordering::Acquire) =>
            {
                discover()
            }
            result => result,
        }?;
        // Device probes can fail during teardown. Never retry a probe or
        // assert that its child exited based on a generic configuration error.
        if !capture {
            runtime.qualify_output(
                &endpoint.engine,
                endpoint.csound_library.as_deref(),
                cancelled,
            )?;
        }
        Ok(endpoint)
    }

    // Check managed IPC before either lookup. Standalone CSD and disk
    // rendering launch a separate process and do not use this endpoint.
    fn discover(
        supported: bool,
        lookup: impl FnOnce() -> Result<Self, String>,
    ) -> Result<Self, String> {
        if !supported {
            return Err(EngineError::UnsupportedPlatform.to_string());
        }
        lookup()
    }

    fn configure(
        &self,
        cancelled: Arc<AtomicBool>,
        directory: Option<PathBuf>,
        meter_manifest: Option<String>,
    ) -> EngineConfig {
        let mut config = EngineConfig::new(self.engine.clone(), self.zmq.clone());
        config.startup_recovery = self.startup.clone();
        config.cancelled = cancelled;
        config.working_directory = directory;
        config.csound_library = self.csound_library.clone();
        config.realtime_output = self.realtime_output.clone();
        config.project = Some(ProjectOutput { meter_manifest });
        config
    }
}

fn spawn_worker(
    name: &str,
    generation: Arc<Mutex<()>>,
    perform: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> io::Result<thread::JoinHandle<Result<(), String>>> {
    thread::Builder::new().name(name.into()).spawn(move || {
        let exclusive = generation
            .lock()
            .map_err(|_| "Previous playback worker failed")?;
        // Keep the generation fence through session teardown, then let
        // join report the panic without poisoning the next Play's fence.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(perform));
        drop(exclusive);
        outcome.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

/// More than the engine repeats after a reason.
const SHOWN_TAIL: usize = 16 * 1024;

/// A performance error's reason and the part of the recent output after it
/// that `shown` does not end with.
fn unshown(shown: &[u8], message: &str) -> String {
    let (reason, tail) = message.split_once('\n').unwrap_or((message, ""));
    let tail = tail.as_bytes();
    let seen = (0..=tail.len().min(shown.len()))
        .rev()
        .find(|&length| shown.ends_with(&tail[..length]))
        .unwrap_or(0);
    format!("{reason}\n{}", String::from_utf8_lossy(&tail[seen..]))
}

/// Only the compiler refusing the orchestra can be the code's fault.
fn compile_rejected(error: &EngineError) -> bool {
    matches!(
        error,
        EngineError::Rejected {
            command: "COMPILE_ORC",
            ..
        }
    )
}

/// Effects that were off and failed to start in this pass. The pass goes on
/// without them, and each leaves one Csound error behind.
#[derive(Default)]
pub(super) struct FailedEffects {
    count: usize,
    /// The end of the last output, where a report may be split.
    tail: Vec<u8>,
}

impl FailedEffects {
    pub(super) fn observe(&mut self, output: &[u8]) -> bool {
        if output.is_empty() {
            return false;
        }
        let marker = blue_data::project::EFFECT_FAILED.as_bytes();
        self.tail.extend_from_slice(output);
        let found = self
            .tail
            .windows(marker.len())
            .filter(|window| *window == marker)
            .count();
        self.count += found;
        // Too short to hold the whole report, so none is counted twice.
        let keep = self.tail.len().min(marker.len() - 1);
        self.tail.drain(..self.tail.len() - keep);
        found > 0
    }

    /// Whether these failures are all that Csound holds against the pass.
    /// `replaced` says that Apply to Audio has sent instruments in this run.
    /// From then on no total of Csound errors ends it, whichever instrument
    /// they came from. Losing the engine or process is another error.
    fn account_for(&self, count: u32, replaced: bool) -> bool {
        count > 0 && (replaced || usize::try_from(count) == Ok(self.count))
    }
}

/// Continue with a plan that dropped the code of effects that are off.
fn report_left_out(
    plan: EnginePlan,
    sounding: &mut Arc<EnginePlan>,
    queue: &live::Queue,
    log: &Log,
) {
    capture(
        "Playing without the code of effects that are off. Turning one on is heard on the next Play.\n"
            .as_bytes(),
        log.clone(),
    );
    *sounding = Arc::new(plan);
    queue.left_out(sounding.clone());
}

impl Request {
    fn perform(
        mut self,
        cancelled: Arc<AtomicBool>,
        pause: Option<PauseEndpoint>,
        current: Arc<Mutex<Observation>>,
    ) -> Result<(), String> {
        #[cfg(test)]
        let null_capture = self.capture_path.is_some();
        #[cfg(not(test))]
        let null_capture = false;
        let mut pass = 1u64;
        // Bind the grant to this worker's Stop token, not the earlier
        // compilation job. A shared startup fallback cannot acquire it.
        let mut delivery = live::Delivery::default();
        if self.shared.is_none()
            && !self.looping
            && self.mixer.is_some()
            && let Some(mut audio) = self.sample_audio.take()
        {
            audio.cancelled = cancelled.clone();
            delivery.sample_audio = Some(Arc::new(audio));
        }
        let mut machines = super::machine_apply::Sender::default();
        // The plan the passes are built and repeated from.
        let mut base = self.plan.clone();
        // What the last pass that started was built from.
        let mut good = base.clone();
        // The end of the engine output already in the console.
        let mut shown = Vec::new();
        while !cancelled.load(Ordering::Acquire) {
            self.queue.check()?;
            if let Some(SharedRequest::Scheduled(_, schedule, _)) = &self.shared {
                schedule.check_health()?;
            }
            let endpoint = Endpoint::open(&self.runtime, &cancelled, null_capture)?;
            let configure = || {
                let config = endpoint.configure(
                    cancelled.clone(),
                    self.directory.clone(),
                    self.meters
                        .as_ref()
                        .map(|meters| meters.manifest().to_owned()),
                );
                #[cfg(test)]
                let config = {
                    let mut config = config;
                    config.capture_path = self.capture_path.clone();
                    config.paced_capture = config.capture_path.is_some();
                    config
                };
                config
            };
            let configure_shared = || {
                let mut config = configure();
                // One pass reads meters through one path. A shared session
                // subscribes to the advisory topic and requests no ordinary
                // meter window.
                config.shared_meters = self
                    .meters
                    .as_ref()
                    .map(|meters| meters.manifest().to_owned());
                config.project = Some(ProjectOutput {
                    meter_manifest: None,
                });
                config
            };
            let config = configure();
            let mut verified_media = None;
            self.queue.check()?;
            if let Some(mut shared) = self.shared.take() {
                let reporting = Reporting {
                    pause: pause.as_ref(),
                    current: &current,
                    meters: self.meters.as_ref(),
                    log: &self.log,
                    plan: &self.plan,
                    queue: &self.queue,
                };
                // Only a shared session reads the advisory topic. The
                // ordinary fallback below keeps its own meter request.
                let config = configure_shared();
                let writer = self.shared_writer.then_some(self.plan.as_ref());
                let scheduled = |config, score| match writer {
                    Some(plan) => {
                        EngineSession::start_scheduled_with_plan(config, score, plan, pass)
                    }
                    None => EngineSession::start_scheduled(config, score, pass),
                };
                let admission = match &mut shared {
                    SharedRequest::Scheduled(score, schedule, orchestra) => {
                        schedule.check_health()?;
                        if let Some(plan) = orchestra {
                            let start = match writer {
                                Some(writer) => EngineSession::start_live_orchestra_with_plan(
                                    configure_shared(),
                                    plan,
                                    writer,
                                    pass,
                                ),
                                None => EngineSession::start_live_orchestra(
                                    configure_shared(),
                                    plan,
                                    pass,
                                ),
                            };
                            match start {
                                Err(EngineError::UnsupportedCapability(_))
                                    if !cancelled.load(Ordering::Acquire) =>
                                {
                                    schedule.check_health()?;
                                    self.queue.check()?;
                                    *orchestra = None;
                                    scheduled(config, score)
                                }
                                result => result,
                            }
                        } else {
                            scheduled(config, score)
                        }
                    }
                    SharedRequest::Stock(score) => {
                        EngineSession::prepare_stock(config, score, pass)
                    }
                    SharedRequest::TrackMedia(media) => match writer {
                        Some(plan) => {
                            EngineSession::start_track_media_with_plan(config, media, plan, pass)
                        }
                        None => EngineSession::start_track_media(config, media, pass),
                    },
                };
                match admission {
                    Ok(session) => {
                        // Test the admitted writer, not just the requested profile.
                        #[cfg(test)]
                        if writer.is_some() && matches!(&shared, SharedRequest::TrackMedia(_)) {
                            capture(
                                "[test] Scheduled Track media writer admitted\n".as_bytes(),
                                self.log.clone(),
                            );
                        }
                        // This worker now owns a published revision. Play,
                        // performance, or completion errors must retire it.
                        let result = match shared {
                            SharedRequest::Scheduled(initial, schedule, orchestra) => schedule
                                .perform(
                                    session,
                                    initial,
                                    orchestra.as_deref(),
                                    &cancelled,
                                    reporting,
                                ),
                            SharedRequest::Stock(score) => {
                                stock::perform(session, score.plan.revision, &cancelled, reporting)
                            }
                            SharedRequest::TrackMedia(media) => track_media::perform(
                                session,
                                media.scope().1,
                                &cancelled,
                                reporting,
                            ),
                        };
                        if let Some(pass) = &self.meters {
                            pass.invalidate();
                        }
                        if let Ok(mut observation) = current.lock() {
                            observation.meters = Metering::Idle;
                        }
                        return result;
                    }
                    Err(EngineError::UnsupportedCapability(reason))
                        if !cancelled.load(Ordering::Acquire) =>
                    {
                        if let SharedRequest::Scheduled(_, schedule, _) = &shared {
                            schedule.fallback_to_prepared()?;
                        }
                        self.queue.check()?;
                        // The host has reaped the rejected candidate before
                        // returning and has published no shared revision.
                        capture(
                            format!(
                                "{} unavailable ({reason}). Playing the prepared Score.\n",
                                shared.label()
                            )
                            .as_bytes(),
                            self.log.clone(),
                        );
                        if let SharedRequest::TrackMedia(media) = shared {
                            verified_media = Some(media);
                        }
                        if let Some((_, published)) = &pause {
                            set_pause_available(published, false);
                        }
                    }
                    Err(error) => {
                        return Err(format!(
                            "{} startup failed. {error} Play again.",
                            shared.label()
                        ));
                    }
                }
            }
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            let mut mixer = self.mixer.take();
            let qualified = if let Some(startup) = &mut mixer {
                let admit = |startup: &mut MixerStartup| {
                    startup.admit(&self.queue, &cancelled, |layout| match layout {
                        MixerStartup::Effects(layout) => {
                            EngineSession::start_live_mixer(configure(), &base, layout, pass)
                        }
                        MixerStartup::Routing(layout, ..) => {
                            EngineSession::start_live_routing(configure(), &base, layout, pass)
                        }
                    })
                };
                let mut admission = admit(startup);
                if pass == 1
                    && !cancelled.load(Ordering::Acquire)
                    && matches!(&admission, Err(e) if compile_rejected(e))
                    && let Some(plan) = self.plan.without_closed_effects()
                {
                    let mut retry = startup.clone();
                    retry.leave_out(&plan);
                    // The first diagnostic may name an effect that is off.
                    self.queue.check()?;
                    admission = admit(&mut retry);
                    if admission.is_ok() {
                        *startup = retry;
                        report_left_out(plan, &mut self.plan, &self.queue, &self.log);
                        base = self.plan.clone();
                    }
                }
                match admission {
                    Ok(session) => {
                        self.queue.activate_admitted_mixer(startup, &session);
                        Some(session)
                    }
                    Err(EngineError::UnsupportedCapability(capability)) => {
                        capture(
                            format!("Engine lacks {capability}. Using ordinary mixer playback.\n")
                                .as_bytes(),
                            self.log.clone(),
                        );
                        mixer = None;
                        self.queue.abandon_mixer();
                        None
                    }
                    Err(e) => {
                        return Err(format!(
                            "Project Play failed during live mixer startup. {e} Play again."
                        ));
                    }
                }
            } else {
                None
            };
            self.queue.check()?;
            let started = qualified.map_or_else(
                || {
                    self.queue.before_start(&cancelled)?;
                    let error = match EngineSession::start_plan(config, &self.plan, pass) {
                        Ok(session) => return Ok(session),
                        Err(error) => error,
                    };
                    // Code of an effect that is off must not keep Play from
                    // starting. Nothing has sounded yet.
                    if pass == 1
                        && !cancelled.load(Ordering::Acquire)
                        && compile_rejected(&error)
                        && let Some(plan) = self.plan.without_closed_effects()
                    {
                        self.queue.before_start(&cancelled)?;
                        let session = EngineSession::start_plan(configure(), &plan, pass)?;
                        report_left_out(plan, &mut self.plan, &self.queue, &self.log);
                        base = self.plan.clone();
                        return Ok(session);
                    }
                    Err(error)
                },
                Ok,
            );
            self.queue.check()?;
            let mut session = match started {
                Ok(session) => session,
                Err(EngineError::UnsupportedCapability(capability))
                    if pass == 1 && self.compatible() =>
                {
                    capture(format!("Engine lacks {capability}. Playing this fixed Score as standalone CSD.\n").as_bytes(),self.log.clone());
                    if let Some(media) = verified_media {
                        media
                            .verify_fallback(&cancelled)
                            .map_err(|e| e.to_string())?;
                    }
                    return self.fallback(&endpoint, &cancelled, current);
                }
                // Applied code can be accepted beside a running program and
                // still not compile from the top. Go back once.
                Err(error) if machines.has_unproven() && !cancelled.load(Ordering::Acquire) => {
                    let mut reason = String::from(
                        "The loop could not start with the applied instrument, so it repeats the previous one.",
                    );
                    let error = error.to_string();
                    capture(format!("{reason} {error}\n").as_bytes(), self.log.clone());
                    // The editor shows Csound's errors, not all of its output.
                    for line in error.lines().filter(|line| line.contains("error,")).take(2) {
                        reason.push('\n');
                        reason.push_str(line.trim());
                    }
                    machines.revert(&self.queue, &good, &reason);
                    self.queue.check()?;
                    base = good.clone();
                    self.plan = Arc::new(delivery.repeat(&base)?);
                    continue;
                }
                Err(error) => {
                    return Err(format!(
                        "Project Play failed. Check Blue Engine and Csound, then retry. {error}"
                    ));
                }
            };
            #[cfg(test)]
            if null_capture && self.plan.ordinary_pan_channels().next().is_some() {
                capture(
                    "[test] Ordinary panned Score admitted\n".as_bytes(),
                    self.log.clone(),
                );
            }
            good = base.clone();
            machines.started();
            if base.engine_helper().is_some() {
                self.queue.serve_machines()?;
            }
            let mut observation_due = Instant::now();
            let mut failed = FailedEffects::default();
            // The pass ran to its end, but Csound counted the failed starts.
            let mut ended_with_failed_effects = false;
            while !cancelled.load(Ordering::Acquire) {
                let state = match session.state() {
                    Ok(state) => state,
                    Err(EngineError::CsoundErrors { count, message })
                        if failed.account_for(count, machines.explains_errors()) =>
                    {
                        capture(unshown(&shown, &message).as_bytes(), self.log.clone());
                        self.queue.finish_pass()?;
                        ended_with_failed_effects = true;
                        break;
                    }
                    Err(error) => return Err(error.to_string()),
                };
                if failed.observe(&state.output) {
                    self.queue.notify(blue_data::project::EFFECT_FAILED);
                }
                if state.lifecycle == Lifecycle::Stopped {
                    self.queue.finish_pass()?;
                }
                if !state.output.is_empty() {
                    capture(state.output.as_slice(), self.log.clone());
                    shown.extend_from_slice(&state.output);
                    shown.drain(..shown.len().saturating_sub(SHOWN_TAIL));
                }
                failed.count += machines.observe(&state.output, &mut base, &self.queue);
                self.queue.check()?;
                if let Some(meters) = &self.meters {
                    if let Some(dynamic) = &state.dynamic_meters
                        && let Err(reason) = meters.publish_dynamic(dynamic)
                    {
                        capture(reason.as_bytes(), self.log.clone());
                    }
                    if state.meters_unavailable {
                        meters.invalidate();
                        capture(
                            "Mixer meter readings unavailable for this pass.\n".as_bytes(),
                            self.log.clone(),
                        );
                    } else if let Some(window) = state.meters.as_ref()
                        && let Err(reason) = meters.publish(window)
                    {
                        meters.invalidate();
                        capture(reason.as_bytes(), self.log.clone());
                    }
                }
                let elapsed = state.sample_frames as f64 / state.sample_rate;
                *current
                    .lock()
                    .map_err(|_| "Cannot publish playback position")? = Observation {
                    epoch: pass - 1,
                    elapsed: Some(elapsed),
                    meters: Metering::active(self.meters.clone()),
                };
                if state.lifecycle == Lifecycle::Stopped {
                    if state.stop_reason != StopReason::Completed
                        || state.csound_errors != Some(0)
                        || state.sample_frames == 0
                    {
                        return Err(format!(
                            "Incomplete Score performance ({:?}, {:?} Csound errors, {} frames). {}",
                            state.stop_reason,
                            state.csound_errors,
                            state.sample_frames,
                            state.last_error
                        ));
                    }
                    break;
                }
                delivery.flush(&base,&self.queue,&mut session,&self.log).map_err(|e|{
                    format!("Live edit could not be confirmed. Play again to hear committed values. {e}")
                })?;
                // A fixed rack may open only after earlier gain edits and
                // cancelled previews have reached the running performer.
                if let Some(startup) = &mixer {
                    self.queue
                        .flush_mixer(startup, &delivery, &mut session, &self.log)?;
                }
                if let Some(pass) = &self.meters {
                    self.queue.sync_meter_routes(pass)?;
                }
                machines.send(&base, &self.queue, &mut session);
                self.queue.check()?;
                if cancelled.load(Ordering::Acquire) {
                    return Ok(());
                }
                let native_pass = state.pass_id.filter(|_| {
                    state.lifecycle == Lifecycle::Running
                        && state.running
                        && state.sample_frames > 0
                });
                self.queue.observe_due(
                    &mut observation_due,
                    Instant::now(),
                    native_pass,
                    |id, channels| {
                        let values = session.observe_automated(id, channels);
                        if cancelled.load(Ordering::Acquire) {
                            None
                        } else {
                            values
                        }
                    },
                );
                self.queue.check()?;
                thread::park_timeout(Duration::from_millis(16));
            }
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            if !ended_with_failed_effects {
                session.stop().map_err(|e| e.to_string())?;
            }
            machines.end_pass(&self.queue, &cancelled);
            self.queue.check()?;
            if !self.looping {
                return Ok(());
            }
            delivery.settle(&base, &self.queue)?;
            self.plan = Arc::new(delivery.repeat(&base)?);
            pass = pass.checked_add(1).ok_or("Playback pass limit reached")?;
            if let Some(meters) = &self.meters {
                self.meters = Some(meters.next().ok_or("Meter pass limit reached")?);
            }
            *current
                .lock()
                .map_err(|_| "Cannot reset playback position")? = Observation {
                epoch: pass - 1,
                elapsed: None,
                meters: Metering::active(self.meters.clone()),
            };
        }
        Ok(())
    }

    fn compatible(&self) -> bool {
        !self.looping
            && self.meters.is_none()
            && self.plan.controls.is_empty()
            && self.plan.playback.mixer_gate_bindings.is_none()
            && self.plan.playback.panner_bindings.is_none()
    }

    fn fallback(
        &self,
        endpoint: &Endpoint,
        cancelled: &AtomicBool,
        current: Arc<Mutex<Observation>>,
    ) -> Result<(), String> {
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        let (mut command, _snapshot) = Performance::command(
            &endpoint.engine,
            &self.plan.playback.csd_text,
            self.directory.as_deref(),
        )
        .map_err(|error| error.to_string())?;
        command.env("CSOUND7RC", "").arg("-d");
        if let Some(path) = &endpoint.csound_library {
            command.env("LIBCSOUND_PATH", path);
        }
        #[cfg(test)]
        let capture = self.capture_path.is_some();
        #[cfg(not(test))]
        let capture = false;
        if capture {
            command.arg("-n");
        } else {
            command.args(
                endpoint
                    .realtime_output
                    .options()
                    .map_err(|error| error.to_string())?,
            );
        }
        command.arg(&_snapshot);
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        let mut process =
            Process::spawn(&mut command, self.log.clone(), None).map_err(|e| e.to_string())?;
        while !cancelled.load(Ordering::Acquire) {
            if let Some(status) = process.child.try_wait().map_err(|e| e.to_string())? {
                if process.draining() {
                    thread::park_timeout(Duration::from_millis(8));
                    continue;
                }
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("Blue Engine exited with {status}"))
                };
            }
            current
                .lock()
                .map_err(|_| "Cannot publish fallback playback position")?
                .elapsed = process.progress.seconds();
            thread::park_timeout(Duration::from_millis(16));
        }
        Ok(())
    }
}

impl Run {
    #[cfg(test)]
    pub(super) fn measured(plan: EnginePlan, meters: MeterPass, dir: &Path, log: Log) -> Self {
        Self::start(
            Request {
                runtime: Runtime::default(),
                shared: None,
                mixer: None,
                sample_audio: None,
                shared_writer: false,
                queue: Default::default(),
                plan: Arc::new(plan),
                directory: Some(dir.to_owned()),
                looping: false,
                meters: Some(meters),
                log,
                capture_path: Some(dir.join("signal.pcm")),
            },
            Arc::default(),
        )
        .unwrap()
    }

    fn start(request: Request, generation: Arc<Mutex<()>>) -> io::Result<Self> {
        let cancelled = Arc::<AtomicBool>::default();
        let latest = Observation {
            epoch: 0,
            elapsed: None,
            meters: Metering::active(request.meters.clone()),
        };
        let current = Arc::new(Mutex::new(latest.clone()));
        let schedule = match &request.shared {
            Some(SharedRequest::Scheduled(_, schedule, _)) => Some(schedule.clone()),
            _ => None,
        };
        let (pause, pause_rx) = if request.shared.is_some() {
            let (handle, endpoint) = pause_channel(next_run());
            (Some(handle), Some(endpoint))
        } else {
            (None, None)
        };
        let token = cancelled.clone();
        let observation = current.clone();
        let worker = spawn_worker("blue-project-play", generation, move || {
            request.perform(token, pause_rx, observation)
        })?;
        Ok(Self {
            schedule,
            audition: None,
            launcher: None,
            pause,
            cancelled,
            current,
            worker: Some(worker),
            latest,
        })
    }
}

/// A plan with nothing to write shares as it is. Otherwise the shared
/// startup must hold exactly the plan's catalog, which excludes automation
/// and pass-private controls. A writable Orchestra also pins the exact
/// startup plan that supplied its manual gain.
fn schedule_matches(
    score: &ScheduledScore,
    orchestra: Option<&LiveOrchestraPlan>,
    plan: &EnginePlan,
    live: Option<&EngineLiveState>,
) -> bool {
    score.document == plan.document
        && score.revision == plan.revision
        && match (
            live.is_some_and(EngineLiveState::requires_ordinary_writer),
            orchestra,
        ) {
            (false, Some(startup)) => !startup.has_live_writer(),
            (false, None) => true,
            (true, candidate) => {
                plan.matches_shared_startup(&score.document, score.revision, &score.startup)
                    && candidate.is_none_or(|startup| startup.matches_live_writer(plan))
            }
        }
}

/// Metering alone never forces the ordinary writer: a shared candidate is
/// prepared with the plan's metering decision and reads its own meters.
/// `metering` is recorded so every later replacement keeps that decision.
fn select_shared(
    candidate: Option<SharedScore>,
    plan: &EnginePlan,
    live: Option<&EngineLiveState>,
    looping: bool,
    metering: bool,
) -> Option<SharedRequest> {
    if looping {
        return None;
    }
    match candidate? {
        SharedScore::Scheduled(score, orchestra)
            if schedule_matches(&score, orchestra.as_deref(), plan, live) =>
        {
            let queue = Schedule::new(
                &score.document,
                score.revision,
                metering,
                orchestra.as_deref().cloned(),
            );
            Some(SharedRequest::Scheduled(score, queue, orchestra))
        }
        SharedScore::Stock(score)
            if score.matches_plan(plan)
                && plan.controls.is_empty()
                && plan.playback.mixer_gate_bindings.is_none() =>
        {
            Some(SharedRequest::Stock(score))
        }
        SharedScore::TrackMedia(media, owner)
            if std::ptr::eq(owner.as_ref(), plan)
                && media.matches_plan(plan)
                && media.matches_catalog(plan) =>
        {
            Some(SharedRequest::TrackMedia(media))
        }
        _ => None,
    }
}

impl Player {
    /// A Score run is confirmed by engine observations. A missing clock
    /// within the same ordinary run can be a loop boundary or startup.
    pub(crate) fn score_follow_session(&self) -> Option<(Arc<AtomicBool>, bool)> {
        let run = self.server.as_ref()?;
        if run.audition.is_some() {
            return None;
        }
        if let Some(status) = self.clips_status() {
            return status
                .state
                .as_ref()?
                .score_participating
                .then(|| (run.cancelled.clone(), true));
        }
        Some((run.cancelled.clone(), self.elapsed().is_some()))
    }

    /// A standalone selection, once its clock has actually started. Shared
    /// auditions live on the launcher and must never stop their parent run.
    pub(crate) fn standalone_audition(&self) -> Option<Arc<AtomicBool>> {
        let run = self.server.as_ref()?;
        run.audition.as_ref()?;
        self.elapsed()?;
        Some(run.token())
    }

    #[cfg(test)]
    pub(crate) fn set_test_audition(&mut self, transport: blue_data::project::Transport) {
        self.set_test_pass(0.);
        self.server.as_mut().unwrap().audition = Some(AuditionClock {
            transport,
            targets: Vec::new(),
        });
    }

    /// A confirmed ordinary pass at `elapsed` seconds, without an engine.
    #[cfg(test)]
    pub(crate) fn set_test_pass(&mut self, elapsed: f64) {
        self.server = Some(Run {
            audition: None,
            schedule: None,
            launcher: None,
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        self.set_test_elapsed(Some(elapsed));
    }

    /// The transport bar also follows detached auditions. A private Machine
    /// may only write against an observed clock that includes this placement.
    pub(crate) fn machine_clock_active(&self, target: &str) -> bool {
        let Some(run) = &self.server else {
            return false;
        };
        if let Some(audition) = &run.audition {
            return audition.targets.iter().any(|id| id == target) && self.elapsed().is_some();
        }
        // Only the ordinary Score pass sounds Machines. The shared launcher
        // admits no Machine voices and Project Audio powers live input only.
        !self.clips_active() && self.elapsed().is_some()
    }

    pub(crate) fn start_audition(
        &mut self,
        plan: Arc<EnginePlan>,
        transport: blue_data::project::Transport,
        targets: Vec<String>,
        cwd: Option<&Path>,
        cx: &mut Context<Self>,
    ) {
        if self.active() {
            return;
        }
        self.start_plan(
            (
                None,
                plan,
                Runtime::capture(crate::settings::runtime_preferences(cx)),
            ),
            (None, None),
            (cwd, None),
            false,
            None,
            cx,
        );
        if let Some(run) = self.server.as_mut() {
            run.audition = Some(AuditionClock { transport, targets });
        }
    }

    pub(crate) fn start_plan(
        &mut self,
        (mixer, plan, runtime): (Option<MixerStartup>, Arc<EnginePlan>, Runtime),
        bindings: (Option<EngineLiveState>, Option<SharedScore>),
        (cwd, sample_audio): (Option<&Path>, Option<blue_host::Options>),
        looping: bool,
        meters: Option<MeterLayout>,
        cx: &mut Context<Self>,
    ) {
        if self.active() {
            return;
        }
        self.failed = false;
        self.reset_messages();
        let bindings = (bindings.0, bindings.1, mixer);
        let compiled = Compiled::new(&plan.document, plan.source_state(), cwd);
        let (mut request, live) = self.plan_request(plan, bindings, cwd, looping, meters, runtime);
        request.sample_audio = sample_audio;
        match Run::start(request, self.generation.clone()) {
            Ok(run) => {
                self.compiled = Some(compiled);
                self.live = live;
                self.server = Some(run);
                self.monitor_run(cx);
            }
            Err(error) => self.fail(error.to_string()),
        }
        cx.notify();
    }

    fn plan_request(
        &self,
        plan: Arc<EnginePlan>,
        bindings: (
            Option<EngineLiveState>,
            Option<SharedScore>,
            Option<MixerStartup>,
        ),
        cwd: Option<&Path>,
        looping: bool,
        meters: Option<MeterLayout>,
        runtime: Runtime,
    ) -> (Request, Option<live::Live>) {
        let (state, candidate, mixer) = bindings;
        let shared = select_shared(candidate, &plan, state.as_ref(), looping, meters.is_some());
        let mut live = state
            .filter(|state| shared.is_none() || state.requires_ordinary_writer())
            .map(|state| live::Live::new(plan.clone(), state));
        let mixer = mixer.filter(|_| live.is_some() && !looping);
        if let Some(live) = &mut live {
            // Freeze the writer set before the worker negotiates playback.
            // A shared-to-ordinary fallback doesn't retroactively authorize
            // edits that arrived while that negotiation was pending.
            // Compiled panners are also present in the ordinary Score's
            // routing companion and both capability fallback paths.
            live.ordinary_panners =
                shared.is_none() && blue_host::engine::supports_ordinary_panners(&plan);
        }
        if let (Some(live), Some(_)) = (&live, &mixer) {
            live.queue().await_mixer();
        }
        if let (Some(live), Some(MixerStartup::Routing(layout, _, state))) = (&mut live, &mixer) {
            live.routed = Some((layout.clone(), state.clone()));
        }
        let request = Request {
            runtime,
            shared_writer: shared.is_some() && live.is_some(),
            sample_audio: None,
            shared,
            mixer,
            queue: live.as_ref().map(live::Live::queue).unwrap_or_default(),
            plan,
            directory: cwd.map(Path::to_path_buf),
            looping,
            meters: meters.map(|layout| MeterPass::new(layout, next_run())),
            log: self.log.clone(),
            #[cfg(test)]
            capture_path: self.test_capture_path.clone(),
        };
        (request, live)
    }

    /// Queue an edit on a sounding schedule. `None` if there is none.
    pub(super) fn submit_scheduled_edit(
        &mut self,
        doc: &blue_data::project::ProjectDocument,
        kind: blue_data::project::LiveEdit,
    ) -> Option<Result<(), String>> {
        self.position?;
        let schedule = self.server.as_ref()?.schedule.as_ref()?;
        if !schedule.active() {
            return None;
        }
        let result = schedule.submit(doc, kind, &self.log);
        if result.is_ok() {
            // Control edits continue from the revision of the move.
            if let Some(live) = &mut self.live {
                live.advance(doc);
                if let Err(error) = live.queue().check() {
                    self.fail_live(error.clone());
                    return Some(Err(error));
                }
            }
            self.refresh_messages();
        }
        Some(result)
    }

    pub(crate) fn ordinary_pause_status(&self) -> Option<OrdinaryPauseState> {
        if self.clips_status().is_some() {
            return None;
        }
        let state = self.server.as_ref()?.pause.as_ref()?.latest;
        state.available.then_some(state)
    }

    pub(crate) fn command_ordinary_pause(
        &mut self,
        run: u64,
        action: OrdinaryPauseCommand,
    ) -> Result<(), String> {
        if self.pending.is_some() {
            return Err("Playback is changing state.".into());
        }
        if self.clips_status().is_some() {
            return Err("Use Launcher controls for this performance.".into());
        }
        if let Some(live) = &self.live {
            live.queue().check()?;
        }
        let server = self.server.as_mut().ok_or("There is no active playback.")?;
        if let Some(schedule) = &server.schedule {
            schedule.check_health()?;
        }
        if server.current.is_poisoned() {
            return Err("Playback observation failed.".into());
        }
        let pause = server
            .pause
            .as_mut()
            .filter(|pause| pause.latest.available)
            .ok_or("This playback pass cannot be paused.")?;
        // Admission and publication share the worker's completion lock. The
        // receiver may finish as soon as try_send succeeds.
        let mut state = pause
            .published
            .lock()
            .map_err(|_| "Transport state unavailable.")?;
        if !state.available || state.run != run || pause.latest.run != run {
            return Err("The playback run was replaced.".into());
        }
        if pause.latest.pending.is_some() || state.pending.is_some() {
            return Err("Wait for the transport command to finish.".into());
        }
        let valid = match action {
            OrdinaryPauseCommand::Pause => !pause.latest.paused,
            OrdinaryPauseCommand::Resume => pause.latest.paused,
        };
        if !valid || state.paused != pause.latest.paused {
            return Err("The transport changed. Try again.".into());
        }
        pause
            .requests
            .try_send(action)
            .map_err(|error| match error {
                std::sync::mpsc::TrySendError::Full(_) => {
                    "The engine is still handling an earlier transport request."
                }
                std::sync::mpsc::TrySendError::Disconnected(_) => "The playback pass has ended.",
            })?;
        state.pending = Some(action);
        pause.latest = *state;
        drop(state);
        if let Some(worker) = &server.worker {
            worker.thread().unpark();
        }
        Ok(())
    }

    pub(super) fn fail_live(&mut self, reason: String) {
        let score = self.score_token();
        if let Some(live) = &self.live {
            live.queue().fail();
        }
        if let Some(run) = &mut self.server {
            run.cancelled.store(true, Ordering::Release);
            if let Some(handle) = &mut run.launcher
                && let Some((pending, _)) = handle.take_live_ready()
            {
                pending.queue().fail();
            }
        }
        self.stop();
        self.fail(reason);
        self.failed_score = score;
    }

    pub(super) fn poll_server(&mut self) {
        let Some(run) = self.server.as_mut() else {
            return;
        };
        let finished = run
            .worker
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished);
        if let Err(reason) = run.observe() {
            return self.fail_live(reason);
        }
        if let Some((_, waiting, was_waiting)) = self.take_clip_notice_update() {
            if waiting {
                self.notify_clip_deferred();
            } else if was_waiting && !self.compiled_waits() {
                self.retract_deferred();
            } else {
                self.refresh_messages();
            }
        }
        self.adopt_live_input();
        if let Some(live) = &self.live
            && let Err(reason) = live.queue().check()
        {
            return self.fail_live(reason);
        }
        self.take_machine_reports();
        let Some(run) = self.server.as_mut() else {
            return;
        };
        self.position = run
            .launcher
            .as_ref()
            .and_then(launcher::Handle::elapsed)
            .or(run.latest.elapsed);
        if run.schedule.as_ref().is_some_and(Schedule::take_notice) {
            self.new_notice = true;
        }
        if let Some(live) = &mut self.live {
            live.epoch = run.latest.epoch;
            live.queue().publish_notices(self);
        }
        if !finished {
            return;
        }
        let mut run = self.server.take().expect("observed server run");
        self.cancel_machine_compilations();
        self.position = None;
        self.live = None;
        match run.worker.take().expect("active server worker").join() {
            Ok(Ok(())) => self.outcome = Some("Finished".into()),
            Ok(Err(e)) => self.fail(e),
            Err(_) => self.fail("Project playback worker failed".into()),
        }
    }
}

#[cfg(test)]
impl Player {
    pub(crate) fn install_test_ordinary_run(&mut self, pausable: bool) -> Option<PauseEndpoint> {
        self.install_test_ordinary_run_with_availability(pausable, pausable)
    }

    pub(crate) fn install_test_ordinary_run_with_availability(
        &mut self,
        has_handle: bool,
        available: bool,
    ) -> Option<PauseEndpoint> {
        let (pause, endpoint) = if has_handle {
            let (mut handle, endpoint) = pause_channel(next_run());
            handle.latest.available = available;
            endpoint.1.lock().unwrap().available = available;
            (Some(handle), Some(endpoint))
        } else {
            (None, None)
        };
        self.server = Some(Run {
            audition: None,
            schedule: None,
            launcher: None,
            pause,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        endpoint
    }

    pub(crate) fn poll_test_server(&mut self) {
        self.poll_server();
    }

    /// A Score pass that serves live edits, as its worker would, without an
    /// engine.
    pub(crate) fn install_test_schedule(
        &mut self,
        document: &blue_data::project::ProjectDocument,
        orchestra: bool,
    ) {
        let plan = Arc::new(document.to_realtime_engine_plan().unwrap());
        self.install_test_schedule_of(plan, document, orchestra);
    }

    pub(crate) fn install_test_schedule_of(
        &mut self,
        plan: Arc<EnginePlan>,
        document: &blue_data::project::ProjectDocument,
        orchestra: bool,
    ) {
        let state = plan.live_state(document).unwrap();
        let compiled = Compiled::stand_in(&plan.document, plan.source_state());
        let writes = state.requires_ordinary_writer();
        let initial = match (orchestra, writes) {
            (false, _) => None,
            (true, false) => document.prepare_live_orchestra().ok(),
            (true, true) => document.prepare_writable_live_orchestra(&plan, false).ok(),
        };
        self.live = writes.then(|| live::Live::new(plan, state));
        let schedule = Schedule::new(document.document_id(), document.revision(), false, initial);
        schedule.serve(orchestra);
        self.set_test_pass(0.5);
        self.compiled = Some(compiled);
        self.position = Some(0.5);
        self.server.as_mut().expect("installed").schedule = Some(schedule);
    }

    /// Play the part of the worker of the run that is installed.
    pub(crate) fn serve_test_schedule(&mut self, orchestra: bool) {
        let run = self.server.as_ref().expect("a run");
        run.schedule.as_ref().expect("a schedule").serve(orchestra);
        self.position = Some(0.5);
    }

    /// Edits that wait for the worker.
    pub(crate) fn test_pending_edits(&self) -> usize {
        let run = self.server.as_ref().expect("a run");
        run.schedule.as_ref().expect("a schedule").pending()
    }

    pub(crate) fn install_test_clips_launcher(
        &mut self,
        document: &blue_data::project::ProjectDocument,
        supports_shared_audition: bool,
        audition_active: bool,
        sample_rate: f64,
        ksmps: u32,
        startup_instruments: Vec<u32>,
    ) -> (
        std::sync::mpsc::Receiver<launcher::TestJob>,
        Arc<Mutex<launcher::LauncherStatus>>,
    ) {
        let (handle, rx, published) = launcher::test_handle(
            document,
            supports_shared_audition,
            audition_active,
            sample_rate,
            ksmps,
            startup_instruments,
        );
        let state = document.history_state();
        self.compiled = Some(Compiled::stand_in(document.document_id(), &state));
        self.server = Some(Run {
            audition: None,
            schedule: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        (rx, published)
    }
}

#[cfg(test)]
mod retirement;
#[cfg(test)]
mod shared_mixer_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_admission_observes_worker_state_before_dispatch() {
        let mut player = Player::default();
        let (requests, published) = player.install_test_ordinary_run(true).unwrap();
        let run = player.ordinary_pause_status().unwrap().run;
        set_pause_available(&published, false);
        assert!(
            player
                .command_ordinary_pause(run, OrdinaryPauseCommand::Pause)
                .is_err()
        );
        assert!(requests.try_recv().is_err());
        set_pause_available(&published, true);
        let worker = std::thread::spawn(move || {
            assert_eq!(requests.recv().unwrap(), OrdinaryPauseCommand::Pause);
            finish_pause_state(&published, true);
        });
        player
            .command_ordinary_pause(run, OrdinaryPauseCommand::Pause)
            .unwrap();
        worker.join().unwrap();
        player.poll_server();
        let state = player.ordinary_pause_status().unwrap();
        assert!(state.paused);
        assert!(state.pending.is_none());
    }

    #[test]
    fn errors_that_come_with_the_end_of_a_pass_are_logged_once() {
        let message = "Csound reported 1 performance error(s)\nshown\nPERF ERROR at the end\n";
        assert_eq!(
            unshown(b"earlier\nshown\n", message),
            "Csound reported 1 performance error(s)\nPERF ERROR at the end\n"
        );
        assert_eq!(unshown(b"", message), message);
        assert_eq!(
            unshown(b"shown\nPERF ERROR at the end\n", message),
            "Csound reported 1 performance error(s)\n"
        );
    }

    #[test]
    fn only_matching_counts_are_explained_until_an_apply() {
        let mut failed = FailedEffects::default();
        assert!(!failed.account_for(3, false));
        assert!(failed.account_for(3, true));
        assert!(!failed.account_for(0, true));
        assert!(failed.observe(blue_data::project::EFFECT_FAILED.as_bytes()));
        assert!(failed.account_for(1, false));
        assert!(!failed.account_for(2, false));
        assert!(failed.account_for(2, true));
        assert!(!FailedEffects::default().account_for(1, false));
    }

    #[test]
    fn score_follow_requires_confirmed_playback_and_excludes_audition() {
        let mut player = Player::default();
        assert!(player.score_follow_session().is_none());
        player.prepare();
        assert!(player.score_follow_session().is_none());
        player.stop();
        let cancelled = Arc::default();
        player.server = Some(Run {
            audition: None,
            schedule: None,
            launcher: None,
            pause: None,
            cancelled: Arc::clone(&cancelled),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let (identity, confirmed) = player.score_follow_session().unwrap();
        assert!(Arc::ptr_eq(&identity, &cancelled));
        assert!(!confirmed);
        player.set_test_elapsed(Some(0.));
        assert!(player.score_follow_session().unwrap().1);

        assert!(player.machine_clock_active("placement:A"));
        player.server.as_mut().unwrap().audition = Some(AuditionClock {
            transport: crate::project::ProjectEditor::untitled()
                .transport()
                .unwrap()
                .clone(),
            targets: vec!["placement:B".into()],
        });
        assert!(!player.machine_clock_active("placement:A"));
        assert!(player.machine_clock_active("placement:B"));
        assert!(player.score_follow_session().is_none());
        player.stop();
        assert!(player.score_follow_session().is_none());
    }

    use blue_data::project::ProjectDocument;

    #[test]
    fn managed_transport_is_checked_before_endpoint_discovery() {
        let result = Endpoint::discover(false, || panic!("unexpected engine discovery"));
        assert_eq!(
            result.err(),
            Some(EngineError::UnsupportedPlatform.to_string())
        );
        let lookup = Endpoint::discover(true, || Err("missing executable".into()));
        assert_eq!(lookup.err().as_deref(), Some("missing executable"));
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        assert_eq!(
            Endpoint::open(&Runtime::default(), &Arc::default(), true).err(),
            Some(EngineError::UnsupportedPlatform.to_string())
        );
    }

    #[test]
    fn packaged_libraries_use_the_executable_directory_and_target_soname() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Blue");
        for (os, name) in [("macos", "libzmq.5.dylib"), ("linux", "libzmq.so.5")] {
            let path = dir.path().join(name);
            assert_eq!(super::packaged_zmq(&exe, os), None);
            std::fs::write(&path, b"fixture").unwrap();
            assert_eq!(super::packaged_zmq(&exe, os), Some(path));
        }
        assert_eq!(super::packaged_zmq(&exe, "other"), None);
    }

    #[test]
    fn windows_zmq_library_discovery_checks_exe_and_engine_dirs_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let exe_dir = dir.path().join("exe");
        let engine_dir = dir.path().join("engine");
        std::fs::create_dir(&exe_dir).unwrap();
        std::fs::create_dir(&engine_dir).unwrap();

        assert_eq!(
            find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
            None
        );

        let engine_zmq = engine_dir.join("zmq.dll");
        std::fs::write(&engine_zmq, b"").unwrap();
        assert_eq!(
            find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
            Some(engine_zmq.clone())
        );

        let engine_v143 = engine_dir.join("libzmq-v143-mt-4_3_5.dll");
        std::fs::write(&engine_v143, b"").unwrap();
        assert_eq!(
            find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
            Some(engine_v143.clone())
        );

        let exe_mt = exe_dir.join("libzmq-mt-4_3_5.dll");
        std::fs::write(&exe_mt, b"").unwrap();
        assert_eq!(
            find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
            Some(exe_mt.clone())
        );

        let exe_plain = exe_dir.join("libzmq.dll");
        std::fs::write(&exe_plain, b"").unwrap();
        assert_eq!(
            find_windows_zmq_library(Some(&exe_dir), Some(&engine_dir)),
            Some(exe_plain)
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn endpoint_open_resolves_engine_before_refusing_realtime_audio_in_tests() {
        let dir = tempfile::tempdir().unwrap();
        let missing = Runtime::capture(crate::engine::runtime::RuntimePreferences {
            engine: dir.path().join("no-engine").display().to_string(),
            ..Default::default()
        });
        assert!(
            Endpoint::open(&missing, &Arc::default(), false)
                .err()
                .expect("missing engine should fail")
                .contains("no-engine")
        );

        let fake_engine = dir.path().join("fake-engine");
        std::fs::write(&fake_engine, b"").unwrap();
        let present = Runtime::capture(crate::engine::runtime::RuntimePreferences {
            engine: fake_engine.display().to_string(),
            ..Default::default()
        });
        assert_eq!(
            Endpoint::open(&present, &Arc::default(), false)
                .err()
                .expect("realtime audio without capture should be refused")
                .as_str(),
            "Refusing to open a real audio device in a test without capture_path."
        );
    }

    #[test]
    fn unavailable_live_state_blocks_start_before_engine_discovery() {
        let request = playback(FIXED);
        let reason = request.queue.fail();
        assert_eq!(
            request.perform(Arc::default(), None, Arc::default()),
            Err(reason)
        );
    }

    fn playback(xml: &str) -> Request {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "play.blue", "engine").ok);
        let plan =
            blue_host::compile_playback_observed(&doc, &Default::default(), Default::default())
                .0
                .unwrap();
        Request {
            runtime: Runtime::default(),
            shared: None,
            mixer: None,
            sample_audio: None,
            shared_writer: false,
            queue: Default::default(),
            plan: Arc::new(plan),
            directory: None,
            looping: false,
            meters: None,
            log: Log::default(),
            capture_path: None,
        }
    }

    const FIXED: &str = include_str!("../../../../rust/fixtures/sine.blue");
    const AUTOMATED: &str = include_str!("../../../../rust/fixtures/automation-gain.blue");

    #[test]
    fn scheduled_admission_requires_the_catalog_for_live_controls() {
        const NOTES: &str = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");
        const MIXER: &str =
            include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");
        let prepare = |xml: &str| {
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(xml, "schedule.blue", "admission").ok);
            let plan = doc.to_realtime_engine_plan().unwrap();
            let score = doc.prepare_scheduled_score().unwrap();
            let state = plan.live_state(&doc).unwrap();
            (plan, score, state)
        };
        let (fixed, mut score, state) = prepare(NOTES);
        assert!(schedule_matches(&score, None, &fixed, Some(&state)));
        score.revision += 1;
        assert!(!schedule_matches(&score, None, &fixed, Some(&state)));

        // Direct output can share a single knob with the live Orchestra,
        // but only on the original compiled plan.
        let frozen_voice = MIXER
            .replace(
                "<enabled>true</enabled><extraRenderTime>",
                "<enabled>false</enabled><extraRenderTime>",
            )
            .replace("blueMixerOut aTone, aTone", "outs aTone, aTone");
        let (plan, score, state) = prepare(&frozen_voice);
        assert_eq!(score.startup.parameters.len(), 1);
        assert!(schedule_matches(&score, None, &plan, Some(&state)));

        let manual = frozen_voice.replace(
            "aEnv linseg 0, 0.005, 1, p3 - 0.010, 1, 0.005, 0\naTone poscil aEnv * p5 * &lt;gain&gt;, p4",
            "aTone poscil 0.12 * &lt;gain&gt;, 440",
        );
        let (plan, score, state) = prepare(&manual);
        let gain = &plan.controls[0];
        assert_eq!(gain.parameter_id, "voice-gain");
        assert!(
            state
                .manual_preview(&gain.owner, &gain.parameter_id, 0.25)
                .is_ok()
        );
        assert!(schedule_matches(&score, None, &plan, Some(&state)));
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&frozen_voice, "schedule.blue", "admission").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let state = plan.live_state(&doc).unwrap();
        let startup = doc.prepare_writable_live_orchestra(&plan, false).unwrap();
        let score = startup.score();
        assert!(schedule_matches(score, Some(&startup), &plan, Some(&state)));
        assert!(!schedule_matches(score, Some(&startup), &plan, None));
        let frozen = doc.prepare_live_orchestra().unwrap();
        assert!(!schedule_matches(score, Some(&frozen), &plan, Some(&state)));
        let other = doc.to_realtime_engine_plan().unwrap();
        assert!(!schedule_matches(
            score,
            Some(&startup),
            &other,
            Some(&state)
        ));

        let (plan, score, state) = prepare(MIXER);
        assert!(!schedule_matches(&score, None, &fixed, None));
        assert!(schedule_matches(&score, None, &plan, None));
        let level = plan
            .controls
            .iter()
            .find(|control| control.parameter_id == "master-level")
            .unwrap();
        assert!(
            state
                .manual_preview(&level.owner, &level.parameter_id, -12.)
                .is_ok()
        );
        assert!(state.requires_ordinary_writer());
        assert!(schedule_matches(&score, None, &plan, Some(&state)));
        let mut stale = score.clone();
        stale.startup.mixer_gate_bindings = None;
        assert!(!schedule_matches(&stale, None, &plan, Some(&state)));
    }

    #[test]
    fn stock_admission_requires_current_fixed_playback() {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(FIXED, "stock.blue", "stock").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let score = doc.prepare_stock_score(&plan).unwrap();
        let select = |score, looping, meters| {
            select_shared(
                Some(SharedScore::Stock(score)),
                &plan,
                None,
                looping,
                meters,
            )
        };
        assert!(matches!(
            select(score.clone(), false, false),
            Some(SharedRequest::Stock(_))
        ));
        let other = doc.to_realtime_engine_plan().unwrap();
        assert!(select(doc.prepare_stock_score(&other).unwrap(), false, false).is_none());
        assert!(select(score.clone(), true, false).is_none());
        assert!(matches!(
            select(score.clone(), false, true),
            Some(SharedRequest::Stock(_))
        ));
        assert!(select(score.clone(), true, true).is_none());
        let mut stale = score.clone();
        stale.plan.revision += 1;
        assert!(select(stale, false, false).is_none());
        let mut wrong_start = score.clone();
        wrong_start.plan.render_start += 0.5;
        assert!(select(wrong_start, false, false).is_none());

        // Match the owner and revision of an ordinary pass with controls.
        // The player must reject even an accidentally attached candidate.
        let bound = playback(AUTOMATED);
        let controlled_score = blue_data::project::StockScore {
            plan: bound.plan.as_ref().clone(),
            ..score
        };
        assert!(
            select_shared(
                Some(SharedScore::Stock(controlled_score)),
                &bound.plan,
                None,
                false,
                false,
            )
            .is_none()
        );
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared stock Score support; paced null audio only"]
    fn stock_worker_finishes_and_replays_the_intact_score() {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(FIXED, "stock.blue", "stock-worker").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let stock = doc.prepare_stock_score(&plan).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let run = |name| {
            let path = dir.path().join(name);
            let log = Log::default();
            let observation = Arc::new(Mutex::new(Observation::default()));
            let request = Request {
                runtime: Runtime::default(),
                shared: Some(SharedRequest::Stock(stock.clone())),
                mixer: None,
                sample_audio: None,
                shared_writer: false,
                queue: Default::default(),
                plan: plan.clone(),
                directory: Some(dir.path().to_owned()),
                looping: false,
                meters: None,
                log: log.clone(),
                capture_path: Some(path.clone()),
            };
            request
                .perform(Arc::default(), None, observation.clone())
                .unwrap();
            let messages = log.lock().unwrap().snapshot().unwrap_or_default();
            assert!(!messages.contains("unavailable"), "{messages}");
            assert!(observation.lock().unwrap().elapsed.unwrap() > 1.9);
            let bytes = std::fs::read(path).unwrap();
            assert_eq!(&bytes[..8], b"BLUEMAST");
            assert!(
                bytes[16..]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
            );
            bytes
        };
        assert_eq!(run("first.pcm"), run("replay.pcm"));
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7 shared Track support; paced null audio only"]
    fn track_media_worker_rejects_replaced_source_then_completes_fresh_play() {
        use crate::test_support::{TRACK_MEDIA, write_track_wave};

        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.wav");
        let options = blue_host::Options {
            audio_root: Some(dir.path().canonicalize().unwrap()),
            ..Default::default()
        };
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(TRACK_MEDIA, "track.blue", "track-worker").ok);
        write_track_wave(&source, 8192, -4096);
        let plan = Arc::new(
            blue_host::compile_playback_observed(&doc, &options, Default::default())
                .0
                .unwrap(),
        );
        let state = plan.live_state(&doc).unwrap();
        let media = blue_host::prepare_track_media(&doc, &options).unwrap();
        let select = |media, owner: &Arc<EnginePlan>, plan: &EnginePlan| {
            select_shared(
                Some(SharedScore::TrackMedia(media, owner.clone())),
                plan,
                Some(&state),
                false,
                false,
            )
        };
        let mut stale_plan = plan.as_ref().clone();
        stale_plan.revision += 1;
        assert!(select(media.clone(), &plan, &stale_plan).is_none());
        let second = tempfile::tempdir().unwrap();
        write_track_wave(&second.path().join("source.wav"), -8192, 4096);
        let other = blue_host::Options {
            audio_root: Some(second.path().canonicalize().unwrap()),
            ..Default::default()
        };
        let foreign = blue_host::compile_playback_observed(&doc, &other, Default::default())
            .0
            .unwrap();
        assert_eq!(foreign.document, plan.document);
        assert_eq!(foreign.revision, plan.revision);
        assert!(select(media.clone(), &plan, &foreign).is_none());
        let run =
            |media, plan: &Arc<EnginePlan>, path: &Path, observation: Arc<Mutex<Observation>>| {
                let shared = select(media, plan, plan);
                let log = Log::default();
                assert!(matches!(&shared, Some(SharedRequest::TrackMedia(_))));
                let request = Request {
                    runtime: Runtime::default(),
                    shared,
                    mixer: None,
                    sample_audio: None,
                    shared_writer: false,
                    queue: Default::default(),
                    plan: plan.clone(),
                    directory: Some(dir.path().to_owned()),
                    looping: false,
                    meters: None,
                    log: log.clone(),
                    capture_path: Some(path.to_owned()),
                };
                let result = request.perform(Arc::default(), None, observation);
                let messages = log.lock().unwrap().snapshot().unwrap_or_default();
                assert!(!messages.contains("unavailable"), "{messages}");
                result
            };
        write_track_wave(&source, -8192, 4096);
        let captured = dir.path().join("current.pcm");
        let stale = run(media, &plan, &captured, Arc::default()).unwrap_err();
        assert!(stale.contains("changed during preparation"), "{stale}");
        assert!(!captured.exists(), "a stale recording reached a performer");

        let observed = Arc::new(Mutex::new(Observation::default()));
        let media = blue_host::prepare_track_media(&doc, &options).unwrap();
        let fresh = Arc::new(
            blue_host::compile_playback_observed(&doc, &options, Default::default())
                .0
                .unwrap(),
        );
        run(media, &fresh, &captured, observed.clone()).unwrap();
        let elapsed = observed.lock().unwrap().elapsed.unwrap();
        assert!((0.35..0.45).contains(&elapsed), "terminal clock {elapsed}");
        let first = std::fs::read(&captured).unwrap();
        assert_eq!(&first[..8], b"BLUEMAST");
        assert!(
            first[16..]
                .as_chunks::<16>()
                .0
                .iter()
                .skip(256)
                .take(1024)
                .any(|frame| {
                    let left = f64::from_le_bytes(frame[..8].try_into().unwrap());
                    let right = f64::from_le_bytes(frame[8..].try_into().unwrap());
                    left < -0.2 && right > 0.1
                })
        );
    }

    #[test]
    fn standalone_fallback_excludes_loops_and_bound_projects() {
        let mut request = playback(FIXED);
        assert!(request.compatible());
        request.looping = true;
        assert!(!request.compatible());
        assert!(!playback(AUTOMATED).compatible());
    }

    #[test]
    #[ignore = "requires pre-71 Blue Engine at BLUE_ENGINE_PATH and ZeroMQ, null audio only"]
    fn old_server_cannot_retry_standalone_without_owner_protection() {
        let dir = tempfile::tempdir().unwrap();
        let play = |xml| {
            let mut request = playback(xml);
            request.capture_path = Some(dir.path().join("fallback.pcm"));
            let log = request.log.clone();
            let result = request.perform(Arc::default(), None, Arc::default());
            (result, log)
        };
        let (result, log) = play(FIXED);
        assert!(result.unwrap_err().contains("Blue Engine exited"));
        let mut player = Player::default();
        player.log = log;
        player.refresh_messages();
        assert!(
            player.messages().contains("standalone CSD")
                && player.messages().contains("--csound-owner-pid"),
            "{}",
            player.messages()
        );
        let (result, _) = play(AUTOMATED);
        assert!(result.unwrap_err().contains("ordinary-terminal-v1"));
    }

    #[test]
    #[ignore = "requires ownership-aware Blue Engine and ZeroMQ, null audio only"]
    fn equivalent_fixed_score_fallback_runs_with_an_owned_engine() {
        let dir = tempfile::tempdir().unwrap();
        let mut request = playback(FIXED);
        request.capture_path = Some(dir.path().join("fallback.pcm"));
        assert!(request.compatible());
        let cancelled = Arc::default();
        let endpoint = Endpoint::open(&request.runtime, &cancelled, true).unwrap();
        request
            .fallback(&endpoint, &cancelled, Arc::default())
            .unwrap();
    }

    #[test]
    fn an_unmetered_mixer_off_score_stays_shared_until_it_loops() {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue"),
                "scheduled.blue",
                "unmetered-shared"
            )
            .ok
        );
        assert!(doc.realtime_meter_dimensions().is_none());
        let plan = doc.to_realtime_engine_plan().unwrap();
        let score = doc.prepare_scheduled_score().unwrap();
        let select = |looping| {
            let candidate = Some(SharedScore::Scheduled(score.clone(), None));
            select_shared(candidate, &plan, None, looping, false)
        };
        let Some(SharedRequest::Scheduled(_, queue, _)) = select(false) else {
            panic!("expected shared playback");
        };
        assert!(!queue.metering());
        assert!(select(true).is_none());
    }

    #[test]
    fn publish_meters_delivers_valid_windows_and_retires_defects() {
        let layout = MeterLayout::new(
            "doc".into(),
            1,
            2,
            vec![crate::engine::MeterStrip {
                csd_key: "0".into(),
                strip_id: "master".into(),
            }],
        )
        .unwrap();
        let pass = MeterPass::new(layout, 1);
        let log = Log::default();
        let valid = blue_host::engine::MeterWindow {
            sequence: 1,
            lanes: vec![[0.25, 0.5, 0.5], [0.1, 0.2, 0.2]],
        };
        publish_meters(&pass, Some(&valid), false, &log);
        assert!(matches!(
            pass.consume(),
            MeterObservation::Data(frame) if frame.sequence == 1
        ));
        // Unavailability flag retires readings without failing.
        publish_meters(&pass, None, true, &log);
        assert!(matches!(
            pass.consume(),
            MeterObservation::Unavailable { .. }
        ));
        // Mismatched lane count invalidates and logs the refusal.
        let bad = blue_host::engine::MeterWindow {
            sequence: 2,
            lanes: vec![[0.1, 0.2, 0.2]],
        };
        publish_meters(&pass, Some(&bad), false, &log);
        assert!(matches!(
            pass.consume(),
            MeterObservation::Unavailable { .. }
        ));
        assert!(
            log.lock()
                .unwrap()
                .snapshot()
                .unwrap_or_default()
                .contains("mismatched")
        );
    }
}
