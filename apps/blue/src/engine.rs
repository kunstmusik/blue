pub(crate) mod input;
mod machine_apply;
pub(crate) use machine_apply::MachineApplyStatus;
mod live;
pub(crate) use live::{AutomatedSubscription, MixerStartup, Preview};
mod meter;
pub(crate) mod offline;
mod output;
pub(crate) mod runtime;
mod server;
pub(crate) mod snapshots;
pub(crate) use server::launcher::LauncherBinding;
#[cfg(test)]
pub(crate) use server::launcher::LauncherResult;
#[cfg(test)]
pub(crate) use server::launcher::TestJob;
pub(crate) use server::launcher::{
    LauncherChange, LauncherCommand, LauncherStatus, Recall, parse_csd_layout,
};
pub(crate) use server::library as client_library;
pub(crate) use server::{OrchestraApplyStatus, OrdinaryPauseCommand};

#[cfg(test)]
mod meter_signals;

use blue_data::project::ProjectDocument;
use gpui_kit::{Context, SharedString, Task};
use meter::MeterPass;
pub(crate) use meter::{MeterFrame, MeterLane, MeterObservation, MeterPassId};
pub(crate) use meter::{MeterLayout, MeterStrip, meter_layout_supported};
use output::capture;
pub(crate) use output::{Log, LogPosition};
use snapshots::Snapshot;
use std::{
    env,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) fn executable() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("BLUE_ENGINE_PATH") {
        return PathBuf::from(path).canonicalize();
    }
    bundled_executable()
}

fn bundled_executable() -> io::Result<PathBuf> {
    let name = format!("blue-engine{}", env::consts::EXE_SUFFIX);
    let sibling = env::current_exe()?.with_file_name(&name);
    if sibling.is_file() || !cfg!(debug_assertions) {
        return Ok(sibling);
    }
    let os = match env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        os => os,
    };
    let arch = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        arch => arch,
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/blue-engine/dist")
        .join(format!("{os}-{arch}"))
        .join(name)
        .canonicalize()
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Build blue-engine or set BLUE_ENGINE_PATH to its executable.",
            )
        })
}

// Zero means no clock yet. One is the first report at audio time zero.
// Limit both the retained data and line size, even for unrelated Csound stdout.
#[derive(Clone, Default)]
struct Progress(
    Arc<AtomicU64>,
    #[cfg(test)] Option<std::sync::mpsc::Sender<(Instant, u64)>>,
);

impl Progress {
    fn read(&self, mut pipe: impl Read) {
        let mut block = [0; 4096];
        let mut line = [0; 64];
        let mut len = 0;
        while let Ok(n) = pipe.read(&mut block) {
            if n == 0 {
                break;
            }
            for &byte in &block[..n] {
                if byte == b'\n' {
                    if len < line.len()
                        && let Some(bytes) = line[..len].strip_prefix(b"BLUE_PROGRESS ")
                        && let Ok(text) = std::str::from_utf8(bytes)
                        && let Ok(micros) = text.trim_end_matches('\r').parse::<u64>()
                        && let Some(value) = micros.checked_add(1)
                    {
                        self.0.fetch_max(value, Ordering::Relaxed);
                        #[cfg(test)]
                        if let Some(observer) = &self.1 {
                            let _ = observer.send((Instant::now(), micros));
                        }
                    }
                    len = 0;
                } else if len < line.len() {
                    line[len] = byte;
                    len += 1;
                }
            }
        }
    }

    fn seconds(&self) -> Option<f64> {
        self.0
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .map(|t| t as f64 / 1_000_000.)
    }
}

struct Performance {
    // Drop the child before removing its snapshot, including on Windows.
    process: Process,
    command: Command,
    _snapshot: Snapshot,
    looping: bool,
}

impl Performance {
    fn command(engine: &Path, text: &str, cwd: Option<&Path>) -> io::Result<(Command, Snapshot)> {
        let snapshot = Snapshot::create(text)?;
        let mut command = blue_host::engine::owned_csound_command(engine);
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        command
            .env("BLUE_ENGINE_REPORT_PROGRESS", "1")
            .arg("-+msg_color=0");
        Ok((command, snapshot))
    }

    fn stage(
        engine: &Path,
        text: &str,
        cwd: Option<&Path>,
        output: &str,
    ) -> io::Result<(Command, Snapshot)> {
        let (mut command, snapshot) = Self::command(engine, text, cwd)?;
        command.arg("-d").arg(output).arg(&snapshot);
        Ok((command, snapshot))
    }

    fn launch(
        engine: &Path,
        text: &str,
        cwd: Option<&Path>,
        looping: bool,
        output: &str,
        log: Log,
        meters: Option<(MeterLayout, u64)>,
    ) -> io::Result<Self> {
        let (mut command, snapshot) = Self::stage(engine, text, cwd, output)?;
        Ok(Self {
            process: Process::spawn(
                &mut command,
                log,
                meters.map(|(layout, run)| MeterPass::new(layout, run)),
            )?,
            command,
            _snapshot: snapshot,
            looping,
        })
    }
}

struct Process {
    child: Child,
    progress: Progress,
    cancel: Arc<AtomicBool>,
    readers: Vec<thread::JoinHandle<()>>,
    meters: Option<MeterPass>,
    meter_reader: Option<thread::JoinHandle<()>>,
    exited: Option<Instant>,
    #[cfg(test)]
    offline_exit: Option<Arc<offline::ExitProbe>>,
    #[cfg(unix)]
    progress_interrupt: Option<std::os::unix::net::UnixStream>,
}

impl Process {
    // Keep final diagnostics after exit, but do not let an inherited pipe
    // delay completion indefinitely. Meter readers never gate completion.
    fn draining(&mut self) -> bool {
        self.readers.iter().any(|r| !r.is_finished())
            && self.exited.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(250)
    }

    fn spawn(command: &mut Command, log: Log, meters: Option<MeterPass>) -> io::Result<Self> {
        Self::spawn_with_progress(command, log, meters, false)
    }

    fn spawn_with_progress(
        command: &mut Command,
        log: Log,
        meters: Option<MeterPass>,
        offline: bool,
    ) -> io::Result<Self> {
        #[cfg(windows)]
        let _ = offline; // Windows keeps its nonblocking pipe availability check.
        command.env_remove(meter::REQUEST_ENV).stdin(Stdio::null());
        let meter_pipe = meters.as_ref().and_then(|pass| {
            let (pipe, writer) = output::meter_pipe().ok()?;
            command
                .env(meter::REQUEST_ENV, pass.manifest())
                .stdin(writer);
            Some(pipe)
        });
        let spawned = output::spawn(command);
        // Release the parent's copy of the writer, even on a failed spawn.
        // A loop prepares a fresh endpoint for its own sequence numbers.
        command.env_remove(meter::REQUEST_ENV).stdin(Stdio::null());
        let (child, stdout, stderr) = spawned?;
        let mut run = Self {
            child,
            cancel: Arc::default(),
            progress: Progress::default(),
            readers: vec![],
            meters,
            meter_reader: None,
            exited: None,
            #[cfg(test)]
            offline_exit: None,
            #[cfg(unix)]
            progress_interrupt: None,
        };
        #[cfg(test)]
        {
            run.progress.1 = log.lock().unwrap().progress_reports.take();
        }
        let pipe = output::Output::new(stderr, &run.cancel);
        run.readers.push(
            thread::Builder::new()
                .name("csound-messages".into())
                .spawn(move || capture(pipe, log))?,
        );
        let pipe = output::Output::new(stdout, &run.cancel);
        #[cfg(unix)]
        let pipe = if offline {
            let mut pipe = pipe;
            // Process already owns the child and readers on any setup error.
            run.progress_interrupt = Some(pipe.wait_for_progress()?);
            pipe
        } else {
            pipe
        };
        let progress = run.progress.clone();
        run.readers.push(
            thread::Builder::new()
                .name("csound-position".into())
                .spawn(move || progress.read(pipe))?,
        );
        if let (Some(pipe), Some(meters)) = (meter_pipe, run.meters.clone()) {
            let pipe = output::Output::new(pipe, &run.cancel);
            run.meter_reader = thread::Builder::new()
                .name("csound-meters".into())
                .spawn(move || meters.read(pipe))
                .ok();
        }
        Ok(run)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        #[cfg(unix)]
        if let Some(stream) = self.progress_interrupt.take() {
            let _ = stream.shutdown(std::net::Shutdown::Read);
        }
        for reader in self.readers.drain(..).chain(self.meter_reader.take()) {
            reader.thread().unpark();
            let _ = reader.join();
        }
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            #[cfg(test)]
            if let Some(probe) = &self.offline_exit {
                probe.reaped(false);
            }
            return;
        }
        let _ = self.child.kill();
        let _wait = self.child.wait();
        #[cfg(test)]
        if _wait.is_ok()
            && let Some(probe) = &self.offline_exit
        {
            probe.reaped(true);
        }
    }
}

fn next_run() -> u64 {
    static NEXT_RUN: AtomicU64 = AtomicU64::new(1);
    NEXT_RUN
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("playback run counter exhausted")
}

/// Says whether what an action was started for still stands.
pub(crate) type Gate = Arc<dyn Fn() -> bool + Send + Sync>;

/// A Score pass from the moment that Play is asked for until it stops.
struct ScorePass {
    startup: Option<Arc<blue_host::engine::StartupRecovery>>,
    /// The preparation that it came from.
    token: Arc<AtomicBool>,
    /// Set for a tool's Play, which needs its permission until the start.
    gate: Option<Gate>,
    /// The project was edited while it was being prepared.
    edited: bool,
    /// The strongest kind of them that a pass may hear.
    heard: Option<blue_data::project::LiveEdit>,
    /// Media was repaired while preparing.
    repaired: bool,
    /// Said for as long as this pass runs.
    notice: Option<&'static str>,
}

#[cfg(test)]
pub(crate) struct EditWatch {
    edited: Arc<AtomicBool>,
    pub(crate) preparation: Arc<AtomicBool>,
}

#[cfg(test)]
impl EditWatch {
    /// Whether an edit reached the player, which must not have cost it the
    /// preparation. `stop` sets no edit, so it can't pass for one.
    pub(crate) fn load(&self, order: Ordering) -> bool {
        assert!(
            !self.preparation.load(order),
            "the preparation was cancelled"
        );
        self.edited.load(order)
    }
}

#[derive(Default)]
pub struct Player {
    score: Option<ScorePass>,
    /// Why the latest run failed.
    failure: Option<String>,
    /// Identity for delayed Score replies, even when refusal cleared the pass.
    failed_score: Option<Arc<AtomicBool>>,
    #[cfg(test)]
    test_meter_frame: Option<MeterFrame>,
    #[cfg(test)]
    test_meter_pass: Option<MeterPass>,
    #[cfg(test)]
    test_input: Option<input::Port>,
    run: Option<Performance>,
    transport_epoch: u64,
    server: Option<server::Run>,
    live: Option<live::Live>,
    compiled: Option<compiled::Compiled>,
    /// A run that was ended so that the Score could play without it, and the
    /// preparation that replaced it.
    replaced: Option<(u64, Arc<AtomicBool>)>,
    #[cfg(test)]
    pub(crate) test_capture_path: Option<PathBuf>,
    #[cfg(test)]
    test_watch: Option<Arc<AtomicBool>>,
    /// Auditions as with an engine that can't render inside Project Audio.
    #[cfg(test)]
    pub(crate) test_without_shared_audition: bool,
    position: Option<f64>,
    finished_with_progress: bool,
    pending: Option<Arc<AtomicBool>>,
    pending_runs: [bool; 4],
    machine_apply_cancels: Vec<(u64, Arc<AtomicBool>, [bool; 4])>,
    audition_restore: Option<Arc<AtomicBool>>,
    // Only background workers lock this. A replay waits for the preceding
    // helper's teardown, including cancellation and reaping the child.
    pub(crate) generation: Arc<Mutex<()>>,
    monitor: Option<Task<()>>,
    log: Log,
    messages: output::PublishedLog,
    outcome: Option<String>,
    pub failed: bool,
    pub(crate) new_notice: bool,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Player {
    pub(crate) fn input_port(
        &self,
        doc: &blue_data::project::ProjectDocument,
    ) -> Option<input::Port> {
        #[cfg(test)]
        if let Some(port) = &self.test_input {
            return port.lease();
        }
        self.clips_status()
            .filter(|s| {
                s.document == doc.document_id() && s.revision == doc.revision() && s.input.ready()
            })
            .and_then(|s| s.input.lease())
    }

    /// The powered input run, whether or not it can take notes right now.
    pub(crate) fn input_run(&self) -> Option<input::Port> {
        #[cfg(test)]
        if let Some(port) = &self.test_input {
            return Some(port.clone());
        }
        self.clips_status().map(|s| s.input.clone())
    }

    /// A powered engine follows input edits at once. A test port does the same.
    #[cfg(test)]
    pub(crate) fn follow_test_input(
        &mut self,
        edit: Option<(
            &blue_data::project::ProjectDocument,
            blue_data::project::LiveEdit,
        )>,
    ) -> bool {
        use blue_data::project::LiveEdit;
        match (&self.test_input, edit) {
            (
                Some(port),
                Some((document, kind @ (LiveEdit::ManagedInput | LiveEdit::Preference))),
            ) => {
                port.follow_edit(document, kind);
                true
            }
            _ => false,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_test_input_port(&mut self, port: Option<input::Port>) {
        self.test_input = port;
    }

    // The cancellation token is also the identity of one playback request.
    // A stopped worker can never satisfy a newer request, even on rapid replay.
    pub fn prepare(&mut self) -> Arc<AtomicBool> {
        self.stop();
        self.failed = false;
        self.reset_messages();
        self.outcome = Some("Generating CSD…".into());
        self.pending_runs = [false; 4];
        self.pending.insert(Arc::default()).clone()
    }

    /// Record which script/library permissions the pending preparation exercises.
    pub(crate) fn note_pending_runs(&mut self, runs: [bool; 4]) {
        if self.pending.is_some() {
            self.pending_runs = runs;
        }
    }

    /// A preparation, and a flag for the published edits that reach the
    /// player while it waits.
    #[cfg(test)]
    pub(crate) fn watch_edits(&mut self) -> EditWatch {
        let preparation = self.prepare();
        let edited = Arc::<AtomicBool>::default();
        self.test_watch = Some(edited.clone());
        EditWatch {
            edited,
            preparation,
        }
    }

    /// `prepare` for the Score, which edits do not cancel.
    #[cfg(test)]
    pub(crate) fn prepare_score(&mut self) -> Arc<AtomicBool> {
        self.prepare_score_request(false)
    }

    pub(crate) fn prepare_score_request(&mut self, interactive: bool) -> Arc<AtomicBool> {
        let token = self.prepare();
        self.score = Some(ScorePass {
            startup: interactive.then(Arc::default),
            token: token.clone(),
            gate: None,
            edited: false,
            heard: None,
            repaired: false,
            notice: None,
        });
        token
    }

    /// The preparation of the Score pass that is preparing or playing.
    pub(crate) fn score_token(&self) -> Option<Arc<AtomicBool>> {
        self.score.as_ref().map(|pass| pass.token.clone())
    }

    /// Whether the pass of `token` has not been stopped or replaced.
    pub(crate) fn runs_score(&self, token: &Arc<AtomicBool>) -> bool {
        self.score
            .as_ref()
            .is_some_and(|pass| Arc::ptr_eq(&pass.token, token))
    }

    pub(crate) fn startup_recovery(&self) -> Option<&Arc<blue_host::engine::StartupRecovery>> {
        let pass = self.score.as_ref()?;
        // A tool's grant is scoped to the original action only.
        pass.gate.is_none().then_some(())?;
        pass.startup.as_ref()
    }

    pub(crate) fn gate_score(&mut self, gate: Gate) {
        if let Some(pass) = &mut self.score {
            pass.gate = Some(gate);
        }
    }

    pub(crate) fn score_allowed(&self) -> bool {
        (self.score.as_ref())
            .and_then(|pass| pass.gate.as_ref())
            .is_none_or(|gate| gate())
    }

    /// Whether the Score is being prepared and takes edits afterwards.
    pub(crate) fn keeps_edits(&self) -> bool {
        (self.score.as_ref().zip(self.pending.as_ref()))
            .is_some_and(|(pass, pending)| Arc::ptr_eq(&pass.token, pending))
    }

    /// An edit made while preparing.
    fn keep_edit(&mut self, kind: blue_data::project::LiveEdit) {
        use blue_data::project::LiveEdit;
        let Some(pass) = &mut self.score else {
            return;
        };
        pass.edited = true;
        match kind {
            LiveEdit::Stored | LiveEdit::Preference | LiveEdit::ManagedInput => {}
            // Only a performance of Clips hears these.
            LiveEdit::Clips => {
                pass.heard.get_or_insert(kind);
            }
            _ => pass.heard = Some(LiveEdit::Compiled),
        }
    }

    /// Whether the project was edited after the Score began to compile.
    pub(crate) fn edited_while_preparing(&self) -> bool {
        self.score.as_ref().is_some_and(|pass| pass.edited)
    }

    /// The pass has started from the older project. Bring it up to date.
    pub(crate) fn catch_up_edits(&mut self, latest: &ProjectDocument) {
        let Some(pass) = self.score.as_mut() else {
            return;
        };
        if !std::mem::take(&mut pass.edited) {
            return;
        }
        let kind = (pass.heard.take()).unwrap_or(blue_data::project::LiveEdit::Stored);
        let repaired = std::mem::take(&mut pass.repaired);
        if self.reconcile(Some((latest, kind))).is_some() {
            self.note_deferred();
        }
        if repaired {
            self.media_repaired();
        }
    }

    #[cfg(test)]
    pub(crate) fn test_log(&mut self) -> SharedString {
        self.refresh_messages();
        self.messages()
    }

    #[cfg(test)]
    pub(crate) fn session_admitted(&self) -> Option<Instant> {
        self.log.lock().unwrap().session_admitted
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub(crate) fn score_failure(&self, token: &Arc<AtomicBool>) -> Option<&str> {
        self.failure().filter(|_| {
            self.failed
                && self
                    .failed_score
                    .as_ref()
                    .is_some_and(|failed| Arc::ptr_eq(failed, token))
        })
    }

    pub fn finish_preparation<T>(
        &mut self,
        token: &Arc<AtomicBool>,
        result: &Result<T, String>,
    ) -> bool {
        if !self.is_preparing(token) {
            return false;
        }
        self.pending = None;
        self.pending_runs = [false; 4];
        if let Err(message) = result {
            self.fail(message.clone());
        }
        true
    }

    fn is_preparing(&self, token: &Arc<AtomicBool>) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, token))
    }

    pub(crate) fn cancel_preparation(&mut self, token: &Arc<AtomicBool>) -> bool {
        if !self.is_preparing(token) {
            return false;
        }
        self.stop();
        true
    }

    /// End the preparation of `token` and say why.
    pub(crate) fn refuse_preparation(&mut self, token: &Arc<AtomicBool>, reason: &str) -> bool {
        let score = self.score_token();
        if !self.cancel_preparation(token) {
            return false;
        }
        self.fail(reason.into());
        self.failed_score = score;
        true
    }

    pub(crate) fn owns_audition_restore(&self, token: &Arc<AtomicBool>) -> bool {
        self.audition_restore
            .as_ref()
            .is_some_and(|owner| Arc::ptr_eq(owner, token))
    }

    pub(crate) fn audition_handoff_active(&self) -> bool {
        self.audition_restore.is_some()
    }

    pub(crate) fn take_audition_restore(&mut self, token: &Arc<AtomicBool>) -> bool {
        if self.active() || !self.owns_audition_restore(token) {
            return false;
        }
        self.audition_restore = None;
        true
    }

    pub(crate) fn preparing(&self) -> bool {
        self.pending.is_some()
    }

    pub fn active(&self) -> bool {
        self.pending.is_some() || self.run.is_some() || self.server.is_some()
    }

    pub fn elapsed(&self) -> Option<f64> {
        self.position
    }

    pub(crate) fn finished_with_progress(&self) -> bool {
        self.finished_with_progress
    }

    #[cfg(test)]
    pub(crate) fn set_test_elapsed(&mut self, seconds: Option<f64>) {
        self.position = seconds;
    }

    pub fn status(&self) -> String {
        if self.active()
            && self
                .startup_recovery()
                .is_some_and(|startup| startup.recovering())
        {
            return "Recovering Audio Engine…".into();
        }
        if let Some(status) = self.clips_status() {
            if status.powered && status.state.is_none() {
                return if status.input.ready() {
                    "Project Audio ready"
                } else {
                    "Preparing Project Audio…"
                }
                .into();
            }
            return status.state.as_ref().map_or_else(
                || "Preparing Clips…".into(),
                |state| {
                    use blue_host::engine::ClipSource;
                    if state.transport == blue_host::engine::ScheduledTransport::Paused {
                        return "Paused".into();
                    }
                    let clips_sound = state
                        .tracks
                        .iter()
                        .any(|track| matches!(track.source, ClipSource::Clip(_)));
                    match (state.score_participating, clips_sound) {
                        (true, true) => "Score and Clips".into(),
                        (true, false) => "Score".into(),
                        (false, true) => "Clips".into(),
                        (false, false) if status.powered => "Project Audio ready".into(),
                        (false, false) => "Clips ready".into(),
                    }
                },
            );
        }
        match self.run.is_some() || self.server.is_some() {
            true => self
                .elapsed()
                .map_or_else(|| "Playing".into(), |s| format!("CSD  {s:.1} s")),
            false => self.outcome.clone().unwrap_or_else(|| "Ready".into()),
        }
    }

    pub fn messages(&self) -> SharedString {
        self.messages.text.clone()
    }

    pub(crate) fn output_position(&self) -> (u64, LogPosition) {
        (self.transport_epoch, self.messages.position)
    }

    pub(crate) fn output_since(&self, cleared: (u64, LogPosition)) -> SharedString {
        if self.transport_epoch == cleared.0 {
            self.messages.since(cleared.1)
        } else {
            self.messages()
        }
    }

    pub(crate) fn report_input(&mut self, error: String, cx: &mut Context<Self>) {
        if let Ok(mut log) = self.log.lock() {
            log.notice(error);
        }
        self.refresh_messages();
        cx.notify();
    }

    /// Observe transport replacement even while idle.
    pub(crate) fn transport_epoch(&self) -> u64 {
        self.transport_epoch
    }

    pub(crate) fn transport_fence(&self) -> Option<u64> {
        self.active().then_some(self.transport_epoch)
    }

    fn reset_messages(&mut self) {
        self.transport_epoch = next_run();
        self.new_notice = false;
        self.log = Log::default();
        self.messages = output::PublishedLog::default();
        self.repeat_pass_notice();
    }

    fn repeat_pass_notice(&mut self) {
        if let Some(notice) = self.score.as_ref().and_then(|pass| pass.notice) {
            self.log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .notice(notice.into());
            self.new_notice = true;
            self.refresh_messages();
        }
    }

    /// The pass now preparing took the place of `run`, and says `notice`.
    pub(crate) fn note_replaced(&mut self, run: u64, notice: &'static str) {
        if let Some(pass) = &mut self.score {
            pass.notice = Some(notice);
            self.replaced = Some((run, pass.token.clone()));
            self.repeat_pass_notice();
        }
    }

    pub(crate) fn replaced_by(&self, run: u64) -> Option<Arc<AtomicBool>> {
        (self.replaced.as_ref())
            .filter(|(old, _)| *old == run)
            .map(|(_, token)| token.clone())
    }

    fn refresh_messages(&mut self) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        self.new_notice |= log.take_reveal();
        if let Some(snapshot) = log.publish() {
            self.messages = snapshot;
        }
    }

    // A Player has one active run. A host already compiling for it watches
    // its own flag so grant revocation can cancel individual requests.
    fn cancel_machine_compilations(&mut self) {
        for (_, cancel, _) in self.machine_apply_cancels.drain(..) {
            cancel.store(true, Ordering::Release);
        }
    }

    pub fn stop(&mut self) {
        #[cfg(test)]
        {
            self.test_meter_frame = None;
            self.test_meter_pass = None;
        }
        self.position = None;
        if let Some(startup) = self.score.take().and_then(|pass| pass.startup) {
            startup.close();
        }
        self.finished_with_progress = false;
        self.audition_restore = None;
        if let Some(pending) = self.pending.take() {
            pending.store(true, Ordering::Release);
            self.outcome = Some("Stopped".into());
        }
        self.pending_runs = [false; 4];
        self.cancel_machine_compilations();
        self.monitor = None;
        self.live = None;
        self.compiled = None;
        let had_process = self.run.take().is_some();
        let had_server = self.server.take().is_some();
        if had_process || had_server {
            self.outcome = Some("Stopped".into());
        }
        self.refresh_messages();
    }

    pub fn start(&mut self, source: &str, cwd: Option<&Path>, cx: &mut Context<Self>) {
        self.start_project(source, cwd, false, cx);
    }

    pub fn start_project(
        &mut self,
        source: &str,
        cwd: Option<&Path>,
        looping: bool,
        cx: &mut Context<Self>,
    ) {
        self.launch_project(source, cwd, looping, None, cx);
    }

    #[cfg(test)]
    pub(crate) fn set_test_meter_frame(&mut self, frame: MeterFrame) {
        self.test_meter_frame = Some(frame);
    }

    #[cfg(test)]
    pub(crate) fn start_test_meters(
        &mut self,
        layout: MeterLayout,
        window: blue_host::engine::MeterWindow,
    ) {
        let pass = MeterPass::new(layout, 1);
        pass.publish(&window).unwrap();
        self.test_meter_pass = Some(pass);
    }

    #[cfg(test)]
    pub(crate) fn publish_test_returns(&self, update: blue_host::engine::DynamicMeters) {
        self.test_meter_pass
            .as_ref()
            .unwrap()
            .publish_dynamic(&update)
            .unwrap();
    }

    pub(crate) fn consume_meters(&self) -> MeterObservation {
        #[cfg(test)]
        if let Some(frame) = &self.test_meter_frame {
            return MeterObservation::Data(frame.clone());
        }
        #[cfg(test)]
        if let Some(pass) = &self.test_meter_pass {
            return pass.consume();
        }
        if self.server.is_none() && self.run.is_none() {
            return MeterObservation::Idle;
        }
        if matches!(
            self.server.as_ref().map(|run| &run.latest.meters),
            Some(server::Metering::Idle)
        ) {
            return MeterObservation::Idle;
        }
        self.meter_pass()
            .map_or(MeterObservation::Unmetered, MeterPass::consume)
    }

    pub(crate) fn clear_meter_peaks(
        &self,
        pass: MeterPassId,
        strip_id: &str,
        csd_key: &str,
    ) -> Option<u64> {
        self.meter_pass()?.clear_peaks(pass, strip_id, csd_key)
    }

    fn meter_pass(&self) -> Option<&MeterPass> {
        #[cfg(test)]
        if let Some(pass) = &self.test_meter_pass {
            return Some(pass);
        }
        if let Some(run) = &self.server {
            let server::Metering::Active(pass) = &run.latest.meters else {
                return None;
            };
            return Some(pass);
        }
        self.run.as_ref()?.process.meters.as_ref()
    }

    fn launch_project(
        &mut self,
        source: &str,
        cwd: Option<&Path>,
        looping: bool,
        layout: Option<MeterLayout>,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        if self.active() {
            return;
        }
        self.failed = false;
        self.finished_with_progress = false;
        self.reset_messages();
        let meters = layout.map(|layout| (layout, next_run()));
        let launch = executable().and_then(|path| {
            Performance::launch(
                &path,
                source,
                cwd,
                looping,
                "-odac",
                self.log.clone(),
                meters,
            )
        });
        match launch {
            Err(error) => self.fail(error.to_string()),
            Ok(run) => {
                self.run = Some(run);
                self.monitor_run(cx);
            }
        }
    }

    fn monitor_run(&mut self, cx: &mut Context<Self>) {
        // The player owns exactly one poll task. Stop cancels it before
        // releasing the child, so a replay cannot inherit an old event.
        self.monitor = Some(cx.spawn(async |player, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let running = player.update(cx, |player, cx| {
                    player.poll();
                    cx.notify();
                    player.active()
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        }));
    }

    pub(super) fn fail(&mut self, error: String) {
        self.position = None;
        self.failed = true;
        self.outcome = Some("Failed".into());
        self.failure = Some(error.clone());
        self.failed_score = self.score_token();
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .notice(error);
        self.refresh_messages();
    }

    fn poll(&mut self) {
        self.new_notice = false;
        self.poll_server();
        self.poll_process();
        self.refresh_messages();
    }

    fn poll_process(&mut self) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        let pass = &mut run.process;
        match pass.child.try_wait() {
            Ok(None) => {
                // Freeze one clock sample for all projections until the next poll.
                self.position = pass.progress.seconds();
                return;
            }
            Ok(Some(exit)) => {
                if pass.draining() {
                    return;
                }
                let complete_clock = pass.progress.seconds().is_some_and(|s| s > 0.)
                    && pass.readers.iter().all(|reader| reader.is_finished());
                if !exit.success() {
                    self.fail(format!("blue-engine exited with {exit}"));
                } else if !run.looping {
                    // A short run can report progress only after the last active poll.
                    self.finished_with_progress = complete_clock;
                    self.outcome = Some("Finished".into());
                } else if !complete_clock {
                    self.fail("Loop stopped. No complete playback clock. Check the render range and update Blue Engine.".into());
                } else {
                    let meters = pass.meters.as_ref().and_then(MeterPass::next);
                    // The optional reader never participates in the progress
                    // drain gate. Replacing this pass cancels its reader.
                    match Process::spawn(&mut run.command, self.log.clone(), meters) {
                        Ok(next) => {
                            self.position = None;
                            run.process = next;
                            return;
                        }
                        Err(error) => self.fail(error.to_string()),
                    }
                }
            }
            Err(error) => self.fail(error.to_string()),
        }
        self.position = None;
        self.run = None;
    }
}

mod compiled;
#[cfg(test)]
mod performances;
#[cfg(test)]
pub(crate) use performances::Performance as TestPerformance;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_shot_commands_require_the_desktop_owner_before_csound_arguments() {
        let (command, _snapshot) = Performance::command(Path::new("engine"), "", None).unwrap();
        let mut args = command.get_args();
        for expected in [
            "--run-csound",
            "--csound-owner-pid",
            &std::process::id().to_string(),
            "--",
        ] {
            assert_eq!(args.next(), Some(std::ffi::OsStr::new(expected)));
        }
    }

    #[test]
    fn cancellation_disarms_late_results_and_leaves_the_new_request_active() {
        let mut player = Player::default();
        let old = player.prepare();
        player.stop();
        assert!(old.load(Ordering::Acquire));
        let new = player.prepare();
        assert!(!player.cancel_preparation(&old));
        assert!(!player.finish_preparation(&old, &Ok("stale".to_owned())));
        assert!(player.active());
        assert!(player.finish_preparation::<String>(&new, &Err("unavailable".into())));
        assert!(!player.active() && player.failed);
        assert!(player.messages().contains("unavailable"));
        let last = player.prepare();
        drop(player);
        assert!(last.load(Ordering::Acquire));
    }

    #[test]
    fn progress_is_monotone_bounded_and_scoped_to_one_pass() {
        let progress = Progress::default();
        progress.read(&b"unrelated\nBLUE_PROGRESS bad\nBLUE_PROGRESS 18446744073709551615\n"[..]);
        assert_eq!(progress.seconds(), None);
        progress.read(&b"BLUE_PROGRESS 0\n"[..]);
        assert_eq!(progress.seconds(), Some(0.));
        let mut bytes = vec![b'X'; 4093];
        bytes.extend_from_slice(
            b"\nBLUE_PROGRESS 123456\r\nBLUE_PROGRESS 1000\nBLUE_PROGRESS 999999",
        );
        progress.read(&bytes[..]);
        assert_eq!(progress.seconds(), Some(0.123456));
        assert_eq!(Progress::default().seconds(), None);
    }

    impl Player {
        /// Use the same snapshot, child and progress reader as Play, directing
        /// output into a fresh directory so tests never open an audio device.
        pub(crate) fn render_test_wave(csd: &str) -> Vec<u8> {
            let dir = tempfile::tempdir().unwrap();
            let mut player = Self::default();
            let run = Performance::launch(
                &executable().unwrap(),
                csd,
                Some(dir.path()),
                false,
                // Csound defaults to AIFF on macOS even with a .wav extension.
                "-Wsorender.wav",
                player.log.clone(),
                None,
            )
            .unwrap();
            let progress = run.process.progress.clone();
            player.run = Some(run);
            let deadline = Instant::now() + Duration::from_secs(10);
            while player.active() {
                player.poll();
                assert!(Instant::now() < deadline, "{}", player.messages());
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(player.status(), "Finished", "{}", player.messages());
            assert!(
                progress.seconds().is_some_and(|s| s > 0.),
                "{}",
                player.messages()
            );
            std::fs::read(dir.path().join("render.wav")).unwrap()
        }
    }

    #[test]
    #[ignore = "requires the current Blue Engine with Csound 7, renders silently with -n"]
    fn offline_project_repeats_one_snapshot_and_stops() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(crate::test_support::UNTITLED, "test", "test")
                .ok
        );
        let mut patch = doc.transport().unwrap().patch;
        patch.range.start = 1.;
        patch.range.end = 1.5;
        patch.range.looping = true;
        doc.apply_transport(patch).unwrap();
        let csd = doc.to_csd().unwrap();
        let mut player = Player::default();
        let run = Performance::launch(
            &executable().unwrap(),
            &csd,
            None,
            true,
            "-n",
            player.log.clone(),
            None,
        )
        .unwrap();
        let snapshot = run._snapshot.to_path_buf();
        let first = run.process.progress.clone();
        player.run = Some(run);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            player.poll();
            assert!(player.active(), "{}", player.messages());
            assert!(Instant::now() < deadline, "loop did not restart");
            if !Arc::ptr_eq(&first.0, &player.run.as_ref().unwrap().process.progress.0) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.elapsed(), None);
        let elapsed = first.seconds().unwrap();
        assert!(
            (elapsed - 0.5).abs() < 0.005,
            "{elapsed} {}",
            player.messages()
        );
        assert_eq!(std::fs::read_to_string(&snapshot).unwrap(), csd);
        player.stop();
        player.poll();
        assert!(!player.active());
        assert!(!snapshot.exists());
        assert_eq!(player.elapsed(), None);
    }

    #[cfg(unix)]
    fn fake_loop(script: &str) -> Player {
        fake_loop_with_meters(script, None)
    }

    #[cfg(unix)]
    fn fake_loop_with_meters(script: &str, meters: Option<MeterPass>) -> Player {
        let mut player = Player::default();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        player.run = Some(Performance {
            process: Process::spawn(&mut command, player.log.clone(), meters).unwrap(),
            command,
            _snapshot: Snapshot::create("").unwrap(),
            looping: true,
        });
        player
    }

    #[cfg(unix)]
    #[test]
    fn a_pass_needs_both_success_and_positive_progress_to_repeat() {
        for script in [
            "exit 0",
            "echo BLUE_PROGRESS 0",
            "echo BLUE_PROGRESS 1; exit 1",
        ] {
            let mut player = fake_loop(script);
            let pass = &mut player.run.as_mut().unwrap().process;
            pass.child.wait().unwrap();
            for reader in pass.readers.drain(..) {
                reader.join().unwrap();
            }
            player.poll();
            assert!(!player.active() && player.failed, "{script}");
            assert_eq!(player.elapsed(), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn one_shot_final_clock_is_available_even_without_an_active_poll() {
        for (script, finished_with_progress) in [
            ("exit 0", false),
            ("echo BLUE_PROGRESS 0", false),
            ("echo BLUE_PROGRESS 1", true),
            ("echo BLUE_PROGRESS 1; exit 1", false),
        ] {
            let mut player = fake_loop(script);
            let run = player.run.as_mut().unwrap();
            run.looping = false;
            run.process.child.wait().unwrap();
            for reader in run.process.readers.drain(..) {
                reader.join().unwrap();
            }
            player.poll();
            assert!(!player.active(), "{script}");
            assert_eq!(
                player.finished_with_progress(),
                finished_with_progress,
                "{script}"
            );
            player.stop();
            assert!(!player.finished_with_progress());
        }
    }

    #[cfg(unix)]
    #[test]
    fn stop_and_drain_timeout_release_both_readers_despite_inherited_output() {
        for stop in [true, false] {
            // A short-lived descendant retains both writers after the shell exits.
            let mut player = fake_loop("sleep 2 & exit 0");
            let pass = &mut player.run.as_mut().unwrap().process;
            pass.child.wait().unwrap();
            let progress = pass.progress.clone();
            progress.0.store(2, Ordering::Relaxed);
            assert_eq!(Arc::strong_count(&progress.0), 3);
            assert_eq!(Arc::strong_count(&player.log), 2);
            if stop {
                player.stop();
            } else {
                pass.exited = Some(Instant::now() - Duration::from_secs(1));
                player.poll();
                assert!(player.failed);
            }
            assert!(!player.active());
            assert_eq!(Arc::strong_count(&progress.0), 1);
            assert_eq!(Arc::strong_count(&player.log), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn stopping_metered_children_releases_all_three_pipe_readers() {
        for _ in 0..3 {
            // Keep the pipes open until Stop. No engine or audio device.
            let mut player = fake_loop_with_meters("exec sleep 30", Some(test_meter_pass()));
            let process = &player.run.as_ref().unwrap().process;
            assert_eq!(process.readers.len(), 2);
            assert!(process.meter_reader.is_some());
            let readers = process.cancel.clone();
            // One cancellation reference per pipe, one on Process and this probe.
            assert_eq!(Arc::strong_count(&readers), 5);
            player.stop();
            assert!(player.run.is_none());
            assert!(readers.load(Ordering::Acquire));
            assert_eq!(Arc::strong_count(&readers), 1);
        }
    }

    #[cfg(unix)]
    fn test_meter_pass() -> MeterPass {
        MeterPass::new(
            MeterLayout::new(
                "project".into(),
                2,
                1,
                vec![MeterStrip {
                    csd_key: "sub_Master".into(),
                    strip_id: "master".into(),
                }],
            )
            .unwrap(),
            3,
        )
    }

    #[cfg(unix)]
    #[test]
    fn requested_stream_closes_and_transfers_a_complete_frame() {
        let script = concat!(
            "test \"$BLUE_ENGINE_METER_REQUEST\" = '1:1:sub_Master' || exit 9; ",
            "printf '1:1:sub_Master\\n\\001\\000\\000\\000\\000\\000\\000\\000",
            "\\000\\000\\200\\076\\000\\000\\200\\077",
            "\\376\\377\\377\\377\\377\\377\\377\\377' >&0",
        );
        let mut player = fake_loop_with_meters(script, Some(test_meter_pass()));
        let process = &mut player.run.as_mut().unwrap().process;
        assert!(process.child.wait().unwrap().success());
        let deadline = Instant::now() + Duration::from_secs(3);
        while !process.meter_reader.as_ref().unwrap().is_finished() {
            assert!(
                Instant::now() < deadline,
                "parent still holds the meter writer"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let MeterObservation::Data(frame) = player.consume_meters() else {
            panic!("expected a complete frame");
        };
        assert_eq!(frame.sequence, 1);
        assert_eq!(
            frame.lanes[0],
            MeterLane {
                rms: 0.25,
                peak: 1.,
                max_peak: 1.
            }
        );
        assert_eq!(
            player.clear_meter_peaks(frame.pass, "master", "sub_Master"),
            Some(1)
        );
        player.stop();
        assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    }

    #[cfg(unix)]
    #[test]
    fn inherited_meter_writer_does_not_hold_the_loop_open() {
        // The background process keeps only the private writer. The shell's
        // progress and diagnostic pipes close as usual at the end of each pass.
        let mut player = fake_loop_with_meters(
            "exec 3>&0; sleep 5 >/dev/null 2>&1 & echo BLUE_PROGRESS 1000000",
            Some(test_meter_pass()),
        );
        let first = player.meter_pass().unwrap().clone();
        let pass_id = match first.consume() {
            MeterObservation::Unavailable { pass, .. } => pass,
            other => panic!("{other:?}"),
        };
        let current = &mut player.run.as_mut().unwrap().process;
        assert!(current.child.wait().unwrap().success());
        for reader in current.readers.drain(..) {
            reader.join().unwrap();
        }
        assert!(!current.meter_reader.as_ref().unwrap().is_finished());
        player.poll();
        assert!(player.active());
        assert!(!player.failed, "{}", player.messages());
        assert!(matches!(
            player.consume_meters(),
            MeterObservation::Unavailable { pass, .. }
                if pass.run == pass_id.run && pass.pass == pass_id.pass + 1
        ));
        assert_eq!(
            player.clear_meter_peaks(pass_id, "master", "sub_Master"),
            None
        );
        player.stop();
        assert!(matches!(player.consume_meters(), MeterObservation::Idle));
    }

    #[cfg(unix)]
    #[test]
    fn ignored_meter_request_preserves_success_and_failure_results() {
        for (success, script) in [
            (true, "echo BLUE_PROGRESS 300000; echo message >&2"),
            (false, "echo BLUE_PROGRESS 300000; echo message >&2; exit 7"),
        ] {
            let mut player = fake_loop_with_meters(script, Some(test_meter_pass()));
            let run = player.run.as_mut().unwrap();
            run.looping = false;
            assert_eq!(run.process.child.wait().unwrap().success(), success);
            for reader in run.process.readers.drain(..) {
                reader.join().unwrap();
            }
            assert!(matches!(
                player.consume_meters(),
                MeterObservation::Unavailable { .. }
            ));
            player.poll();
            assert!(!player.active());
            assert_eq!(player.failed, !success);
            assert!(player.messages().contains("message"));
            assert!(matches!(player.consume_meters(), MeterObservation::Idle));
        }
    }

    #[cfg(unix)]
    #[test]
    fn unmetered_process_removes_an_injected_request() {
        let log = Log::default();
        let mut command = Command::new("/bin/sh");
        command
            .env(meter::REQUEST_ENV, "not an app-owned request")
            .args(["-c", r#"test -z "${BLUE_ENGINE_METER_REQUEST+x}""#]);
        let mut process = Process::spawn(&mut command, log, None).unwrap();
        assert!(process.child.wait().unwrap().success());
    }

    #[cfg(unix)]
    #[test]
    fn playback_position_changes_only_on_poll() {
        let mut player = fake_loop("exec sleep 10");
        assert!(matches!(
            player.consume_meters(),
            MeterObservation::Unmetered
        ));
        let progress = player.run.as_ref().unwrap().process.progress.clone();
        progress.read(&b"BLUE_PROGRESS 0\n"[..]);
        assert_eq!(player.elapsed(), None);
        player.poll();
        progress.read(&b"BLUE_PROGRESS 1000000\n"[..]);
        assert_eq!(player.elapsed(), Some(0.));
        assert_eq!(player.status(), "CSD  0.0 s");
        player.poll();
        assert_eq!(player.elapsed(), Some(1.));
        player.stop();
        assert_eq!(player.elapsed(), None);
    }

    #[test]
    fn clearing_published_output_preserves_pending_bytes_notices_and_new_runs() {
        let mut player = Player::default();
        player.log.lock().unwrap().notice("warning".into());
        capture(&b"before"[..], player.log.clone());
        player.refresh_messages();
        capture(&b" after"[..], player.log.clone());
        let cleared = player.output_position();
        assert!(player.output_since(cleared).is_empty());
        player.refresh_messages();
        assert_eq!(player.output_since(cleared), " after");
        assert_eq!(player.messages(), "warning\n\nbefore after");

        // A repeated diagnostic is a new delivery, even with identical text.
        player.log.lock().unwrap().notice("warning".into());
        player.refresh_messages();
        assert_eq!(player.output_since(cleared), "warning\n\n after");
        assert!(player.log.lock().unwrap().retract("warning"));
        player.refresh_messages();
        assert_eq!(player.output_since(cleared), " after");

        let cleared = player.output_position();
        capture(&[0xff, b'x'][..], player.log.clone());
        player.refresh_messages();
        assert_eq!(player.output_since(cleared), "�x");
        let cleared = player.output_position();
        capture(&vec![b'a'; output::LOG_LIMIT + 1][..], player.log.clone());
        player.refresh_messages();
        assert_eq!(player.output_since(cleared).len(), output::LOG_LIMIT);
        let cleared = player.output_position();
        player.reset_messages();
        capture(&b"before"[..], player.log.clone());
        player.refresh_messages();
        assert_eq!(player.output_since(cleared), "before");
    }

    #[test]
    fn output_retains_the_tail_and_reuses_unchanged_snapshots() {
        let mut player = Player::default();
        let mut bytes = vec![b'a'; output::LOG_LIMIT + 5000];
        bytes.extend_from_slice(b"done");
        capture(&bytes[..], player.log.clone());
        assert!(player.messages().is_empty());
        player.poll();
        let snapshot = player.messages();
        assert_eq!(snapshot.len(), output::LOG_LIMIT);
        assert!(snapshot.ends_with("done"));
        player.poll();
        assert_eq!(snapshot.as_ptr(), player.messages().as_ptr());
        capture(&b" after poll"[..], player.log.clone());
        player.stop();
        assert!(player.messages().ends_with("done after poll"));
        player.prepare();
        assert!(player.messages().is_empty());
    }

    #[test]
    fn diagnostic_log_recovers_after_poisoning() {
        let mut player = Player::default();
        let log = player.log.clone();
        let poisoned = thread::spawn(move || {
            let _lock = log.lock().unwrap();
            panic!("poison the diagnostic log");
        });
        assert!(poisoned.join().is_err());
        capture(&b"still available"[..], player.log.clone());
        player.poll();
        assert_eq!(player.messages(), "still available");
    }
}
