//! The launcher uses the same Player run and exclusive project-engine lock
//! as Score playback. GPUI submits intents; this worker owns all engine I/O.
mod admission;
mod player;
mod preparation;
mod refresh;
mod worker;
use super::compiled::Compiled;
use super::{
    Endpoint, FailedEffects, Metering, Observation, Request, Run, Schedule, SharedRequest,
    compile_rejected, spawn_worker,
};
use crate::{
    engine::{
        Log, MeterLayout, MeterPass, Player, capture,
        input::{LiveTargets, Performer, Port},
        next_run,
        runtime::Runtime,
    },
    project::SharedScore,
};
#[cfg(test)]
use admission::channel;
use blue_data::project::{
    EngineLiveState, EnginePlan, LiveMixerRoutingStartup, MeterBindingMap,
    PreparedAutomatedLauncher, PreparedClipScore, ProjectDocument, ScheduledScore,
};
use blue_host::engine::{
    ClipChange, ClipEntry, ClipGrid, ClipResultCode, ClipSessionState, ClipSource, ClipTicket,
    DeliveryError, EngineConfig, EngineError, EngineSession, EngineState, ScheduledTransport,
};
use gpui_kit::Context;
use refresh::can_refresh_clips;
use refresh::{ClipGraphBase, ClipGraphState, ClipRefreshChannel, ClipRefresher};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

const REQUESTS: usize = 32;
const REPORTS: usize = 64;
const AUDITION_BUSY: &str = "Stop playback and release live input before auditioning.";

#[derive(Clone, Debug)]
pub(crate) enum LauncherChange {
    Play { clip_id: String, entry: ClipEntry },
    Stop(u32),
}

#[derive(Clone, Debug)]
pub(crate) enum LauncherCommand {
    Power,
    YieldAudition {
        token: Arc<AtomicBool>,
        reply: SyncSender<bool>,
    },
    Scene {
        changes: Vec<LauncherChange>,
        grid: ClipGrid,
    },
    StopClip(String),
    StopAll(ClipGrid),
    Cancel(u64),
    CancelTrack(u64, u32),
    PlayScore,
    Pause,
    Resume,
    Park,
    Audition(Box<blue_data::project::ScheduledScore>),
    StopAudition,
    Return(Vec<u32>, ClipGrid),
    Seek(f64),
    Loop(Option<(f64, f64)>),
}

#[derive(Clone, Debug)]
pub(crate) struct LauncherResult {
    pub(crate) request: u64,
    pub(crate) native_id: Option<u64>,
    pub(crate) code: ClipResultCode,
    pub(crate) message: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct LauncherBinding {
    pub(crate) clip_id: String,
    pub(crate) track_key: u32,
    /// Instance ID used for the next launch of this clip.
    pub(crate) instance_id: u64,
    /// Additional active/queued/retained instance IDs belonging to this clip
    /// (for example, a sounding loop after a mode change or an older one-shot
    /// still finishing after an edit).
    pub(crate) retained_instances: Arc<[u64]>,
}

impl LauncherBinding {
    pub(crate) fn matches_instance(&self, id: u64) -> bool {
        id == self.instance_id || self.retained_instances.contains(&id)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LauncherStatus {
    pub(crate) input: Port,
    pub(crate) powered: bool,
    /// Published with the worker observation that proved the initial ticket.
    pub(crate) startup_confirmed: bool,
    /// Only a mode-owned host follows subsequent preference changes.
    /// Explicit Power remains held until the user switches it off.
    pub(crate) mode_hold: Arc<OnceLock<AtomicBool>>,
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) run: u64,
    pub(crate) state: Option<Arc<ClipSessionState>>,
    /// Last applied member per performance Track, ordered by native frame and
    /// within-frame order. A new launch can reuse the exact same instance.
    pub(crate) activations: Arc<BTreeMap<u32, (u64, u32)>>,
    pub(crate) bindings: Arc<[LauncherBinding]>,
    /// The Tracks this performance compiled, in the order of its track keys,
    /// by group and Track id.
    pub(crate) tracks: Option<Arc<[(String, String)]>>,
    pub(crate) results: Vec<LauncherResult>,
    pub(crate) ordinary: bool,
    pub(crate) supports_shared_audition: bool,
    pub(crate) audition_active: bool,
    pub(crate) startup_instruments: Arc<[u32]>,
    pub(crate) score_clock: Option<(f64, f64)>,
    pub(crate) score_end: Option<f64>,
    /// Why the Score of a session compiled again for Play cannot share it.
    pub(crate) score_refused: Option<String>,
    /// Clip-specific refusal, limit, or engine-rejection message(s), naming each clip.
    pub(crate) clip_notice: Option<String>,
    /// True only when at least one clip edit could not reach the running pass.
    pub(crate) clips_waiting: bool,
    /// Document revision most recently settled by the clip refresher.
    pub(crate) clip_refresh_revision: u32,
}

impl LauncherStatus {
    fn observe_start(
        &mut self,
        result: &LauncherResult,
        token: u64,
        within_deadline: bool,
    ) -> Result<bool, String> {
        self.startup_confirmed = confirm_start(result, token, within_deadline)?;
        Ok(self.startup_confirmed)
    }

    /// All published snapshots share this run's hold. Once acquired, release
    /// waits for the worker's idle checks even if the user changes back at once.
    pub(crate) fn sync_mode_hold(&self, always_on: bool, busy: bool) {
        if let Some(hold) = self.mode_hold.get() {
            hold.store(always_on || busy, Ordering::Release);
        } else if always_on
            && self.startup_confirmed
            && !self.powered
            && !self.ordinary
            && self.input.ready()
            && self.state.as_ref().is_some_and(|state| {
                state.run_token != 0
                    && matches!(
                        state.transport,
                        ScheduledTransport::Playing | ScheduledTransport::Paused
                    )
            })
        {
            self.mode_hold.get_or_init(|| AtomicBool::new(true));
        }
    }

    /// Stop can arrive before the worker publishes its next observation.
    pub(crate) fn can_park(&self) -> bool {
        self.powered || (!self.ordinary && self.mode_hold.get().is_some() && self.input.ready())
    }

    pub(crate) fn observe_state(&mut self, state: impl Into<Arc<ClipSessionState>>) {
        let state = state.into();
        if self
            .state
            .as_ref()
            .is_some_and(|old| old.run_token != state.run_token)
        {
            self.activations = Arc::default();
        }
        // Effects are incremental. A graph publication can also drain them
        // between polls, so merge retained receipts by application order.
        // Admission order alone would misorder quantized commands.
        for receipt in state
            .effects
            .iter()
            .map(|effect| &effect.receipt)
            .chain(&state.results)
        {
            if receipt.code != ClipResultCode::Applied || receipt.run_token != state.run_token {
                continue;
            }
            let Some(order) = receipt.frame_order else {
                continue;
            };
            for member in &receipt.members {
                if self
                    .activations
                    .get(&member.track_key)
                    .is_none_or(|old| *old < order)
                {
                    Arc::make_mut(&mut self.activations).insert(member.track_key, order);
                }
            }
        }
        self.state = Some(state);
    }

    fn audition_fence(&self) -> Option<(u64, u64)> {
        (self.powered
            && !self.ordinary
            && !self.audition_active
            && self.input.ready()
            && self.state.as_ref().is_none_or(|state| {
                state.transport == ScheduledTransport::Parked
                    && !state.score_participating
                    && state.tracks.iter().all(|track| {
                        track.pending.is_none() && !matches!(track.source, ClipSource::Clip(_))
                    })
            })
            && self.results.iter().all(|result| finished(result.code)))
        .then_some((
            self.run,
            self.state.as_ref().map_or(0, |state| state.run_token),
        ))
    }
}

// A native submission may have taken effect even if its reply never arrives.
// A refusal before submission leaves the command available for ordinary Play.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DispatchClaim {
    Cancelled,
    Launcher,
    Fallback { run: u64, request: u64 },
}

pub(crate) struct Recall {
    gate: crate::engine::Gate,
    claim: OnceLock<DispatchClaim>,
}

impl Recall {
    pub(crate) fn new(gate: crate::engine::Gate) -> Arc<Self> {
        Arc::new(Self {
            gate,
            claim: OnceLock::new(),
        })
    }

    pub(crate) fn wanted(&self) -> bool {
        self.claim.get().is_none() && (self.gate)()
    }

    fn claim(&self, choice: DispatchClaim) -> bool {
        // Never call the permission gate under a lock. A competing cancellation
        // wins even when this check started before the permission was revoked.
        if !self.wanted() {
            self.recall();
            return false;
        }
        self.claim.set(choice).is_ok()
    }

    pub(crate) fn send(&self) -> bool {
        self.claim(DispatchClaim::Launcher)
    }

    /// Called after the gate closes. Once claimed, reconcile the result instead.
    pub(crate) fn recall(&self) -> bool {
        *self.claim.get_or_init(|| DispatchClaim::Cancelled) == DispatchClaim::Cancelled
    }

    pub(crate) fn matches_fallback(&self, run: u64, request: u64) -> bool {
        self.claim.get() == Some(&DispatchClaim::Fallback { run, request })
    }
}

struct PendingPlay {
    run: u64,
    request: u64,
    recall: Arc<Recall>,
}

struct Job {
    // A deferred Scene can be cancelled before submission. Only the
    // startup job may require startup confirmation, even after a retry.
    initial: bool,
    targets: Option<Box<ClipTargets>>,
    recall: Option<Arc<Recall>>,
    observed_run: u64,
    id: u64,
    command: LauncherCommand,
}

// A graph refresh can bind a new or moved bin only after enqueue. Retain
// the immutable observation and compare just the eventual destinations.
struct ClipTargets {
    state: Arc<ClipSessionState>,
    activations: Arc<BTreeMap<u32, (u64, u32)>>,
    stopped_clip: Option<(u32, u64)>,
    cancellation: Option<u64>,
}

fn sounding(status: &LauncherStatus, id: &str) -> Option<(u32, u64)> {
    let binding = status.bindings.iter().find(|b| b.clip_id == id)?;
    status
        .state
        .as_ref()?
        .tracks
        .iter()
        .find_map(|track| match track.source {
            ClipSource::Clip(instance) if binding.matches_instance(instance) => {
                Some((track.track_key, instance))
            }
            _ => None,
        })
}

impl ClipTargets {
    fn capture(command: &LauncherCommand, status: &LauncherStatus) -> Option<Box<Self>> {
        let mut stopped_clip = None;
        let mut cancellation = None;
        match command {
            LauncherCommand::StopClip(id) => stopped_clip = sounding(status, id),
            LauncherCommand::Cancel(request) | LauncherCommand::CancelTrack(request, _) => {
                cancellation = status
                    .results
                    .iter()
                    .find(|r| r.request == *request)
                    .and_then(|r| r.native_id);
            }
            LauncherCommand::Scene { .. } | LauncherCommand::Return(..) => {}
            _ => return None,
        }
        Some(Box::new(Self {
            state: status.state.clone()?,
            activations: status.activations.clone(),
            stopped_clip,
            cancellation,
        }))
    }

    fn current(&self, command: &LauncherCommand, status: &LauncherStatus) -> bool {
        let Some(state) = status.state.as_deref() else {
            return false;
        };
        if state.run_token != self.state.run_token {
            return false;
        }
        let unchanged = |key| {
            let at = |s: &ClipSessionState| {
                s.tracks
                    .iter()
                    .find(|t| t.track_key == key)
                    .map(|t| (t.source, t.pending.map(|p| (p.command_id, p.source))))
            };
            self.activations.get(&key) == status.activations.get(&key)
                && at(&self.state) == at(state)
        };
        match command {
            LauncherCommand::StopClip(id) => self.stopped_clip.is_some_and(|(key, instance)| {
                sounding(status, id) == Some((key, instance)) && unchanged(key)
            }),
            LauncherCommand::Scene { changes, .. } => changes.iter().all(|change| match change {
                LauncherChange::Stop(key) => unchanged(*key),
                LauncherChange::Play { clip_id, .. } => status
                    .bindings
                    .iter()
                    .find(|binding| binding.clip_id == *clip_id)
                    .is_none_or(|binding| unchanged(binding.track_key)),
            }),
            LauncherCommand::Return(keys, _) => keys.iter().copied().all(unchanged),
            LauncherCommand::Cancel(_) | LauncherCommand::CancelTrack(..) => {
                let Some(native) = self.cancellation else {
                    return false;
                };
                let members = |s: &ClipSessionState| {
                    s.tracks.iter()
                    .filter(|t| !matches!(command, LauncherCommand::CancelTrack(_, key) if t.track_key != *key))
                    .filter(|t| t.pending.is_some_and(|p| p.command_id == native))
                    .map(|t| t.track_key).collect::<Vec<_>>()
                };
                let before = members(&self.state);
                !before.is_empty() && before == members(state) && before.into_iter().all(unchanged)
            }
            _ => true,
        }
    }
}

impl Job {
    fn stale_targets(&self, status: &LauncherStatus) -> bool {
        self.targets
            .as_ref()
            .is_some_and(|targets| !targets.current(&self.command, status))
    }
}

pub(super) type LiveReady = crate::engine::live::Live;

use crate::engine::live::StartupEdit;
pub(super) type Unheard = (Box<ProjectDocument>, StartupEdit);

pub(super) struct Handle {
    /// For the command being queued.
    recall: Option<Arc<Recall>>,
    requests: SyncSender<Job>,
    published: Arc<Mutex<LauncherStatus>>,
    live_ready: Arc<Mutex<Option<LiveReady>>>,
    /// The newest edit of a project whose Project Audio is still compiling,
    /// and whether any such edit has to wait for the next Play.
    unheard: Arc<Mutex<Option<Unheard>>>,
    /// Cleared once the worker knows whether a live pass is coming.
    compiling: Arc<AtomicBool>,
    latest: LauncherStatus,
    /// The document revision the session's startup, and so its meter layout, came from.
    started: u32,
    transport_request: Option<u64>,
    park_after_request: bool,
    /// Set while this session was compiled again in order to play the Score.
    for_play: Option<PendingPlay>,
    /// Why this session started without its clips, when scripts are why.
    left_out: Option<String>,
    /// The kinds of permission (JavaScript, Java, External, Clojure libraries) that
    /// starting this session runs.
    runs: [bool; 4],
    /// Set once they have run.
    ran: Arc<AtomicBool>,
    /// Background single-clip preparation worker for this session.
    refresher: Option<ClipRefresher>,
    // Frozen at admission. Only already installed numeric loops may refresh.
    // An edit can never grant a fresh launch or new media access.
    audio_bin: bool,
    audio_revoked: Arc<AtomicBool>,
    /// Last clip notice echoed into the Player log (for deduplication).
    last_clip_notice: Option<String>,
    /// Whether the last observed clip refresh left waiting edits.
    last_clips_waiting: bool,
}

struct Startup {
    runtime: Runtime,
    document: ProjectDocument,
    directory: Option<PathBuf>,
    /// The runtimes granted at launch.
    host: blue_host::Options,
    /// Compiled again for Play: say so if the Score cannot share.
    for_play: bool,
    ordinary: Option<Request>,
    /// The metering decision of the ordinary plan, kept by every shared
    /// startup of this run.
    metering: bool,
    log: Log,
    #[cfg(test)]
    capture_path: Option<PathBuf>,
}

#[derive(Debug)]
enum LauncherError {
    Unavailable(String),
    Failed(String),
}

impl LauncherError {
    fn message(self) -> String {
        match self {
            Self::Unavailable(message) | Self::Failed(message) => message,
        }
    }
}

impl From<String> for LauncherError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for LauncherError {
    fn from(message: &str) -> Self {
        Self::Failed(message.into())
    }
}

/// The shared meter pass of one launcher session. The engine renders for the
/// whole session, so the pass stays live while input is powered or a Clip
/// track sounds. A parked unpowered session shows no readings, and a new
/// Score stint never inherits the readings of the one before it.
struct Pass {
    current: MeterPass,
    /// The native run of the last Score stint this pass reported.
    stint: Option<u64>,
    /// True after Stop/Park cleared this pass to `Idle`.
    idle: bool,
    observation: Arc<Mutex<Observation>>,
}

impl Pass {
    fn new(current: MeterPass, observation: Arc<Mutex<Observation>>) -> Self {
        Self {
            current,
            stint: None,
            idle: false,
            observation,
        }
    }

    /// Apply one Clip observation. The host reports no readings for a
    /// session that renders nothing, so the run shows none either. Returns
    /// the pass that receives this observation's readings.
    fn observe(&mut self, state: &ClipSessionState, powered: bool) -> Option<MeterPass> {
        if !state.reports_meters(powered) {
            self.idle = self.stint.is_some() || self.idle;
            self.current.invalidate();
            self.show(Metering::Idle);
            return None;
        }
        if self.rotates(state.run_token) {
            self.current.invalidate();
            if let Some(next) = self.current.next() {
                self.current = next;
            }
            self.idle = false;
        }
        self.stint = Some(state.run_token);
        self.show(Metering::Active(self.current.clone()));
        Some(self.current.clone())
    }

    fn rotates(&self, run_token: u64) -> bool {
        self.idle || self.stint.is_some_and(|stint| stint != run_token)
    }

    fn deliver(
        &mut self,
        state: &ClipSessionState,
        returns: Option<&blue_host::engine::DynamicMeters>,
        powered: bool,
        log: &Log,
    ) {
        // Readings that arrive with a new stint were published by the previous one.
        let rotates = self.rotates(state.run_token);
        if let Some(current) = self.observe(state, powered) {
            if rotates {
                super::publish_meters(&current, None, false, log);
            } else {
                super::publish_meters(
                    &current,
                    state.meters.as_ref(),
                    state.meters_unavailable,
                    log,
                );
                // A removal can arrive without a new audio window. Rebind
                // even then, so neither peak clears nor readings can cross
                // into another lifetime of the same authored Subchannel.
                if let Some(returns) = returns
                    && let Err(reason) = current.publish_dynamic(returns)
                {
                    capture(reason.as_bytes(), log.clone());
                }
            }
        }
    }

    /// A live-input session has no transport. It shows its pass until it ends.
    fn observe_input(&mut self, state: &mut EngineState, log: &Log) {
        self.show(Metering::Active(self.current.clone()));
        super::publish_meters(
            &self.current,
            state.meters.take().as_ref(),
            state.meters_unavailable,
            log,
        );
    }

    fn show(&self, meters: Metering) {
        if let Ok(mut observation) = self.observation.lock() {
            observation.meters = meters;
        }
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.current.invalidate();
        self.show(Metering::Idle);
    }
}

type SharedRouting = (Arc<LiveMixerRoutingStartup>, Arc<EngineLiveState>);

/// The controls of a launcher startup, handed to the UI once it runs.
struct Controls<'a> {
    orchestra: Option<(&'a ProjectDocument, Schedule)>,
    automated: Option<(&'a ProjectDocument, &'a PreparedAutomatedLauncher)>,
    plan: Arc<EnginePlan>,
    state: EngineLiveState,
    routing: Option<SharedRouting>,
    inserts: Option<SharedRouting>,
    require_routing: bool,
    hand_over: HandOver,
}

/// Where the worker gives the UI its running controls.
#[derive(Clone)]
struct HandOver {
    ready: Arc<Mutex<Option<LiveReady>>>,
    /// Edits the UI made while the worker was still starting.
    unheard: Arc<Mutex<Option<Unheard>>>,
}

impl HandOver {
    /// Queue the edits made while starting, so that they are delivered before
    /// the first note is asked for, then hand the UI the controls.
    fn publish(
        &self,
        plan: Arc<EnginePlan>,
        state: EngineLiveState,
        queue: crate::engine::live::Queue,
        routing: Option<SharedRouting>,
    ) -> Result<(), String> {
        let sealed = plan.requires_send_automation();
        let mut live = LiveReady::new_live_input(plan, state, queue.clone());
        if let Some((layout, state)) = routing {
            queue.activate_routing(&layout);
            live.routed = Some((layout, state));
        }
        // Held meanwhile so the UI sees these controls with any later edit.
        let mut ready = self
            .ready
            .lock()
            .map_err(|_| "Live control handoff failed.")?;
        let held = self
            .unheard
            .lock()
            .map_err(|_| "Held live edits unavailable.")?
            .take();
        if let Some(unheard) = held {
            if sealed
                && (!live.plan.compiled_from(&unheard.0)
                    || unheard.0.revision() != live.plan.revision)
            {
                return Err("The project changed while installing saved Send automation. Start playback again.".into());
            }
            live.catch_up(unheard);
        }
        queue.check()?;
        *ready = Some(live);
        Ok(())
    }
}

fn confirm_start(
    result: &LauncherResult,
    run_token: u64,
    within_deadline: bool,
) -> Result<bool, String> {
    match result.code {
        ClipResultCode::Applied if run_token != 0 => Ok(true),
        ClipResultCode::Reserved | ClipResultCode::Ready if within_deadline => Ok(false),
        ClipResultCode::Reserved | ClipResultCode::Ready | ClipResultCode::Applied => {
            Err("Blue Engine did not confirm the first playback request.".into())
        }
        code => Err(result
            .message
            .clone()
            .unwrap_or_else(|| format!("The first playback request ended with {code:?}."))),
    }
}

fn finished(code: ClipResultCode) -> bool {
    !matches!(code, ClipResultCode::Reserved | ClipResultCode::Ready)
}

pub(crate) fn parse_csd_layout(csd: &str) -> Option<(f64, u32)> {
    let header = csd
        .split_once("<CsInstruments>")
        .map(|(_, rest)| rest)
        .unwrap_or(csd);
    let value = |label: &str| {
        header.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == label).then_some(value.trim())
        })
    };
    let rate = value("sr")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|r| r.is_finite() && *r > 0.)?;
    let quantum = value("ksmps")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&k| k > 0)?;
    Some((rate, quantum))
}

#[cfg(test)]
pub(crate) struct TestJob(
    pub(crate) LauncherCommand,
    pub(crate) u64,
    pub(crate) Option<Arc<Recall>>,
);

#[cfg(test)]
pub(super) fn test_handle(
    document: &ProjectDocument,
    supports_shared_audition: bool,
    audition_active: bool,
    sample_rate: f64,
    ksmps: u32,
    startup_instruments: Vec<u32>,
) -> (Handle, Receiver<TestJob>, Arc<Mutex<LauncherStatus>>) {
    let (mut handle, rx, _) = channel(document, LauncherCommand::Power);
    let _ = rx.try_recv();
    let guard = Performer::new(handle.latest.input.clone());
    handle.latest.powered = true;
    // It has compiled its session.
    handle.compiling.store(false, Ordering::Release);
    handle.latest.supports_shared_audition = supports_shared_audition;
    handle.latest.audition_active = audition_active;
    handle.latest.startup_instruments = startup_instruments.into();
    handle.latest.state = Some(Arc::new(ClipSessionState {
        frame: 0,
        run_token: 1,
        beat: 0.,
        pass: 0,
        applied_revision: document.revision(),
        applied_wire_revision: u64::from(document.revision()) + 1,
        limits: blue_host::engine::ClipLimits::default(),
        retained_clips: vec![],
        commands_in_flight: false,
        sample_rate,
        ksmps,
        transport: if audition_active {
            ScheduledTransport::Playing
        } else {
            ScheduledTransport::Parked
        },
        score_participating: false,
        audition_active,
        loop_range: None,
        tracks: vec![],
        results: vec![],
        effects: vec![],
        output: vec![],
        meters: None,
        meters_unavailable: false,
    }));
    let published = handle.published.clone();
    *published.lock().unwrap() = handle.latest.clone();
    let (tx_out, rx_out) = sync_channel(REQUESTS);
    thread::spawn(move || {
        let _guard = guard;
        while let Ok(job) = rx.recv() {
            if tx_out
                .send(TestJob(job.command, job.id, job.recall))
                .is_err()
            {
                break;
            }
        }
    });
    (handle, rx_out, published)
}

#[cfg(test)]
mod tests;
