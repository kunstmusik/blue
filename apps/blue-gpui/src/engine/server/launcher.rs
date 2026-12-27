//! The launcher uses the same Player run and exclusive project-engine lock
//! as Score playback. GPUI submits intents; this worker owns all engine I/O.
mod refresh;
use super::compiled::Compiled;
use super::{
    Endpoint, FailedEffects, Metering, Observation, Request, Run, SharedRequest, compile_rejected,
    spawn_worker,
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
use blue_data::project::{
    EngineLiveState, EnginePlan, LiveMixerRoutingStartup, MeterBindingMap, PreparedClipScore,
    ProjectDocument, ScheduledScore,
};
use blue_host::engine::{
    ClipChange, ClipEntry, ClipGrid, ClipResultCode, ClipSessionState, ClipSource, ClipTicket,
    DeliveryError, EngineConfig, EngineError, EngineSession, EngineState, ScheduledTransport,
};
use gpui_kit::Context;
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

pub(super) type Unheard = (Box<ProjectDocument>, bool);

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

impl Handle {
    pub(super) fn check_health(&self) -> Result<(), &'static str> {
        if self.published.is_poisoned()
            || self.live_ready.is_poisoned()
            || self.unheard.is_poisoned()
        {
            return Err("Clip playback coordination failed. Start playback again.");
        }
        self.refresher.as_ref().map_or(Ok(()), ClipRefresher::check)
    }

    fn take_fallback(&mut self) -> Option<(u64, crate::engine::Gate)> {
        // Session capabilities may arrive one poll before the job's receipt.
        // Neither another request's refusal nor an empty result list suffices.
        let play = self.for_play.as_ref()?;
        if self.latest.run != play.run || self.latest.score_refused.is_none() {
            return None;
        }
        if self.check_health().is_err() {
            play.recall.recall();
            self.for_play = None;
            return None;
        }
        let result = self
            .latest
            .results
            .iter()
            .find(|r| r.request == play.request)?;
        if !finished(result.code) {
            return None;
        }
        let PendingPlay {
            run,
            request,
            recall,
        } = self.for_play.take()?;
        if result.code != ClipResultCode::Rejected || result.native_id.is_some() {
            recall.recall();
            return None;
        }
        recall
            .claim(DispatchClaim::Fallback { run, request })
            .then(|| (run, recall.gate.clone()))
    }

    fn queue(
        &mut self,
        document: &ProjectDocument,
        command: LauncherCommand,
    ) -> Result<u64, String> {
        self.check_health()?;
        if self.latest.ordinary {
            return Err("Score is using ordinary playback in this run.".into());
        }
        if document.document_id() != self.latest.document
            || document.revision() != self.latest.revision
        {
            return Err("The project changed. Start a new Clip performance.".into());
        }
        if self.audio_bin {
            match &command {
                LauncherCommand::Scene { changes, .. } => {
                    if changes
                        .iter()
                        .any(|item| matches!(item, LauncherChange::Play { .. }))
                    {
                        if self.audio_revoked.load(Ordering::Acquire) {
                            return Err("Audio folder access has been withdrawn.".into());
                        }
                        if document.revision() != self.started {
                            return Err("The audio bin changed. Stop and launch it again.".into());
                        }
                    }
                }
                LauncherCommand::StopClip(_)
                | LauncherCommand::StopAll(_)
                | LauncherCommand::Cancel(_)
                | LauncherCommand::CancelTrack(..)
                | LauncherCommand::Park => {}
                _ => return Err("Stop the audio bin before starting another transport.".into()),
            }
        }
        self.enqueue(command)
    }

    fn enqueue(&mut self, command: LauncherCommand) -> Result<u64, String> {
        self.check_health()?;
        if matches!(&command, LauncherCommand::Audition(_)) {
            if !self.latest.powered || !self.latest.supports_shared_audition {
                return Err("Shared in-engine audition is unavailable.".into());
            }
            if self.transport_request.is_some() {
                return Err("Wait for the transport command to finish.".into());
            }
            let id = next_run();
            let observed_run = self.latest.state.as_ref().map_or(0, |s| s.run_token);
            self.requests
                .try_send(Job {
                    targets: None,
                    recall: self.recall.take(),
                    id,
                    command,
                    observed_run,
                })
                .map_err(|error| match error {
                    std::sync::mpsc::TrySendError::Full(_) => {
                        "The Clip engine is still handling earlier requests."
                    }
                    std::sync::mpsc::TrySendError::Disconnected(_) => {
                        "The Clip performance has ended."
                    }
                })?;
            self.transport_request = Some(id);
            return Ok(id);
        }
        if matches!(&command, LauncherCommand::StopAudition) {
            let id = next_run();
            let observed_run = self.latest.state.as_ref().map_or(0, |s| s.run_token);
            self.requests
                .try_send(Job {
                    targets: None,
                    recall: self.recall.take(),
                    id,
                    command,
                    observed_run,
                })
                .map_err(|error| match error {
                    std::sync::mpsc::TrySendError::Full(_) => {
                        "The Clip engine is still handling earlier requests."
                    }
                    std::sync::mpsc::TrySendError::Disconnected(_) => {
                        "The Clip performance has ended."
                    }
                })?;
            self.transport_request = Some(id);
            return Ok(id);
        }
        if self.latest.audition_active && !matches!(&command, LauncherCommand::Park) {
            return Err("Stop the active audition before controlling Clips.".into());
        }
        if let Some(request) = self.transport_request
            && self.latest.powered
            && matches!(command, LauncherCommand::Park)
        {
            self.park_after_request = true;
            if let Some(refresher) = &self.refresher {
                refresher.cancel_parked_launch(request);
            }
            // Stop also gives up the Play that this session was compiled for.
            self.for_play = None;
            return Ok(request);
        }
        let Some(observed_run) = self
            .latest
            .state
            .as_ref()
            .map(|state| state.run_token)
            .filter(|&run| {
                run != 0
                    || (self.latest.powered
                        && self.latest.input.ready()
                        && matches!(
                            &command,
                            LauncherCommand::Scene { .. } | LauncherCommand::PlayScore
                        ))
            })
        else {
            return Err(self
                .left_out
                .clone()
                .unwrap_or_else(|| "The Clip performance is still starting.".into()));
        };
        if matches!(
            &command,
            LauncherCommand::Scene { .. } | LauncherCommand::Return(..)
        ) && self
            .latest
            .state
            .as_ref()
            .is_some_and(|s| s.transport == ScheduledTransport::Paused)
        {
            return Err("Resume playback before reserving a Clip transition.".into());
        }
        let control = matches!(
            &command,
            LauncherCommand::Pause | LauncherCommand::Resume | LauncherCommand::Park
        );
        if self.transport_request.is_some() {
            return Err("Wait for the transport command to finish.".into());
        }
        if control {
            let valid = self
                .latest
                .state
                .as_ref()
                .is_some_and(|state| match command {
                    LauncherCommand::Pause => state.transport == ScheduledTransport::Playing,
                    LauncherCommand::Resume => state.transport == ScheduledTransport::Paused,
                    LauncherCommand::Park => {
                        self.latest.powered
                            && matches!(
                                state.transport,
                                ScheduledTransport::Playing
                                    | ScheduledTransport::Paused
                                    | ScheduledTransport::Draining
                            )
                    }
                    _ => false,
                });
            if !valid {
                return Err("The transport changed. Try again.".into());
            }
        }
        let id = next_run();
        self.requests
            .try_send(Job {
                targets: ClipTargets::capture(&command, &self.latest),
                recall: self.recall.take(),
                id,
                command,
                observed_run,
            })
            .map_err(|error| match error {
                std::sync::mpsc::TrySendError::Full(_) => {
                    "The Clip engine is still handling earlier requests."
                }
                std::sync::mpsc::TrySendError::Disconnected(_) => "The Clip performance has ended.",
            })?;
        if control
            || (self.latest.powered
                && self
                    .latest
                    .state
                    .as_ref()
                    .is_some_and(|s| s.transport == ScheduledTransport::Parked))
        {
            self.transport_request = Some(id);
        }
        Ok(id)
    }

    pub(super) fn elapsed(&self) -> Option<f64> {
        let state = self.latest.state.as_ref()?;
        let (start, seconds_per_beat) = self.latest.score_clock?;
        state
            .score_participating
            .then_some((state.beat - start).max(0.) * seconds_per_beat)
    }

    /// Whether edits are being held for a live pass that is still coming.
    pub(super) fn holds_edits(&self) -> bool {
        !self.latest.ordinary && self.compiling.load(Ordering::Acquire)
    }

    /// Edits that were held for a live pass which is not coming.
    pub(super) fn drop_held_edits(&mut self) -> bool {
        !self.compiling.load(Ordering::Acquire) && self.take_unheard().is_some()
    }

    pub(super) fn take_live_ready(&mut self) -> Option<(LiveReady, Option<Unheard>)> {
        let ready = self.live_ready.lock().ok()?.take()?;
        Some((ready, self.take_unheard()))
    }

    fn take_unheard(&self) -> Option<Unheard> {
        self.unheard.lock().ok()?.take()
    }

    pub(super) fn refresh(&mut self) {
        if let Ok(status) = self.published.lock() {
            if status.run != self.latest.run {
                return;
            }
            // Only UI-side input configuration can advance the document
            // revision independently of the immutable native schedule.
            let revision = self.latest.revision;
            self.latest = status.clone();
            self.latest.revision = revision;
            if let Some(id) = self.transport_request
                && self
                    .latest
                    .results
                    .iter()
                    .any(|r| r.request == id && finished(r.code))
            {
                self.transport_request = None;
            }
        }
        // A start can advance the native token. Wait for its own receipt before
        // sending Stop to this same powered session. Coalesce repeated stops.
        if self.park_after_request
            && self.transport_request.is_none()
            && (self
                .latest
                .state
                .as_ref()
                .is_some_and(|s| s.transport == ScheduledTransport::Parked)
                || self.enqueue(LauncherCommand::Park).is_ok())
        {
            self.park_after_request = false;
        }
    }
}

impl Player {
    pub(crate) fn transport_pending(&self) -> bool {
        let Some(run) = self.server.as_ref() else {
            return false;
        };
        run.launcher
            .as_ref()
            .is_some_and(|handle| handle.transport_request.is_some())
            || run
                .pause
                .as_ref()
                .is_some_and(|pause| pause.latest.pending.is_some())
    }

    pub(crate) fn audition_yield_fence(&self) -> Option<(u64, u64)> {
        // A parked observation can predate a Score or Scene start queued by the UI.
        if self.pending.is_some() || self.transport_pending() {
            return None;
        }
        self.clips_status()?.audition_fence()
    }

    pub(crate) fn request_audition_yield(
        &mut self,
        fence: (u64, u64),
    ) -> Result<(Arc<AtomicBool>, Receiver<bool>), String> {
        if self.audition_yield_fence() != Some(fence) {
            return Err(AUDITION_BUSY.into());
        }
        let run = self.server.as_ref().ok_or(AUDITION_BUSY)?;
        let launcher = run.launcher.as_ref().ok_or(AUDITION_BUSY)?;
        launcher.check_health()?;
        if let Some(live) = &self.live {
            live.queue().check()?;
        }
        let token = Arc::new(AtomicBool::new(false));
        let (reply, response) = sync_channel(1);
        launcher
            .requests
            .try_send(Job {
                targets: None,
                recall: None,
                observed_run: fence.1,
                id: next_run(),
                command: LauncherCommand::YieldAudition {
                    token: token.clone(),
                    reply,
                },
            })
            .map_err(|_| AUDITION_BUSY.to_owned())?;
        self.pending = Some(token.clone());
        self.audition_restore = Some(token.clone());
        if let Some(worker) = &run.worker {
            worker.thread().unpark();
        }
        Ok((token, response))
    }

    pub(crate) fn finish_audition_yield(
        &mut self,
        token: &Arc<AtomicBool>,
        accepted: bool,
    ) -> bool {
        if !self.is_preparing(token) || !self.owns_audition_restore(token) {
            return false;
        }
        if !accepted {
            self.pending = None;
            self.audition_restore = None;
            return true;
        }
        self.server = None;
        self.live = None;
        self.score = None;
        self.monitor = None;
        self.position = None;
        self.finished_with_progress = false;
        self.failed = false;
        self.reset_messages();
        self.outcome = Some("Generating CSD…".into());
        true
    }

    pub(in crate::engine) fn accept_input_revision(
        &mut self,
        document: &ProjectDocument,
        kind: blue_data::project::LiveEdit,
    ) -> bool {
        let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) else {
            return false;
        };
        let status = &mut handle.latest;
        // Media runs have no managed input. Send even Blue Live edits
        // through normal graph reconciliation instead of advancing only input.
        if handle.audio_bin {
            return false;
        }
        if !status.ordinary
            && status.input.ready()
            && status.document == document.document_id()
            && status.revision.checked_add(1) == Some(document.revision())
        {
            status.input.follow_edit(document, kind);
            status.revision = document.revision();
            true
        } else {
            false
        }
    }

    /// An input edit advances a running session's document without replacing
    /// its startup, so the startup's meter layout still describes it.
    pub(in crate::engine) fn launcher_keeps_meters(
        &self,
        started: u32,
        document: &str,
        revision: u32,
    ) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| {
                handle.started == started
                    && !handle.latest.ordinary
                    && handle.latest.document == document
                    && handle.latest.revision == revision
            })
    }

    pub(in crate::engine) fn take_live_input_ready(
        &mut self,
    ) -> Option<(LiveReady, Option<Unheard>)> {
        self.server.as_mut()?.launcher.as_mut()?.take_live_ready()
    }

    pub(in crate::engine) fn holds_live_edits(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(Handle::holds_edits)
    }

    pub(in crate::engine) fn drop_held_live_edits(&mut self) -> bool {
        self.server
            .as_mut()
            .and_then(|run| run.launcher.as_mut())
            .is_some_and(Handle::drop_held_edits)
    }

    pub(in crate::engine) fn has_clip_refresher(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
            .is_some_and(ClipRefresher::has_base)
    }

    pub(in crate::engine) fn queue_clip_refresh(&self, document: &ProjectDocument) -> bool {
        let Some(refresher) = self
            .server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
        else {
            return false;
        };
        if !refresher.has_base() {
            return false;
        }
        refresher.enqueue(document);
        true
    }

    pub(in crate::engine) fn clips_waiting(&self) -> bool {
        self.clips_status()
            .is_some_and(|status| status.clips_waiting)
    }

    pub(in crate::engine) fn take_clip_notice_update(
        &mut self,
    ) -> Option<(Option<String>, bool, bool)> {
        let handle = self.server.as_mut()?.launcher.as_mut()?;
        let notice = handle.latest.clip_notice.clone();
        let waiting = handle.latest.clips_waiting;
        if notice == handle.last_clip_notice && waiting == handle.last_clips_waiting {
            return None;
        }
        let was_waiting = handle.last_clips_waiting;
        handle.last_clip_notice = notice.clone();
        handle.last_clips_waiting = waiting;
        Some((notice, waiting, was_waiting))
    }

    /// Stand for a session that is still compiling.
    #[cfg(test)]
    pub(crate) fn set_test_compiling(&mut self) {
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            handle.compiling.store(true, Ordering::Release);
        }
    }

    pub(in crate::engine) fn advance_live_input_revision(
        &mut self,
        document: &ProjectDocument,
        // `None` once the project is back to what was compiled.
        deferred: Option<bool>,
    ) {
        // A Score pass keeps its own controls until the launcher publishes
        // the graph that replaces them.
        let waiting = self.live.as_ref().is_none_or(|live| !live.live_input);
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            if waiting
                && !handle.audio_bin
                && !handle.latest.ordinary
                && let Ok(mut unheard) = handle.unheard.lock()
            {
                let earlier = unheard.take().is_some_and(|(_, deferred)| deferred);
                let deferred = deferred.is_some_and(|new| earlier || new);
                *unheard = Some((Box::new(document.clone()), deferred));
            }
            handle.latest.input.advance_revision(document);
            handle.latest.revision = document.revision();
        }
    }

    pub(crate) fn start_clips(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        first: LauncherCommand,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        let owner = (cwd, host, launch_jar);
        self.start_session(document, owner, (first, None), false, cx)
    }

    fn start_session(
        &mut self,
        document: ProjectDocument,
        (cwd, host, launch_jar): (Option<&Path>, blue_host::Options, Option<&Path>),
        first: (LauncherCommand, Option<Arc<Recall>>),
        for_play: bool,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        if self.active() {
            return Err("Stop the current performance before starting a new Clip owner.".into());
        }
        self.audition_restore = None;
        self.failed = false;
        self.reset_messages();
        let left_out = crate::script_permission::clips_left_out(&document, &host, launch_jar, cx);
        let startup = Startup {
            runtime: Runtime::capture(crate::settings::runtime_preferences(cx)),
            metering: crate::project::metering_requested(&document),
            document,
            directory: cwd.map(Path::to_owned),
            host,
            for_play,
            ordinary: None,
            log: self.log.clone(),
            #[cfg(test)]
            capture_path: self.test_capture_path.clone(),
        };
        let compiled = Compiled::new(
            startup.document.document_id(),
            &startup.document.history_state(),
            startup.directory.as_deref(),
        );
        let document = startup.document.clone();
        let (mut run, first_id) = startup
            .start_with_recall(first, self.generation.clone())
            .map_err(|error| error.to_string())?;
        if let Some(handle) = &mut run.launcher {
            handle.left_out = left_out;
        }
        self.compiled = Some(compiled);
        self.keep_transport(&document);
        self.server = Some(run);
        self.monitor_run(cx);
        cx.notify();
        Ok(first_id)
    }

    /// Replace a session that the project has moved on from with one of the
    /// current project, then give it `command`. Project Audio stays on.
    /// Returns the new run and the command's request.
    pub(crate) fn restart_clips(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        (command, recall): (LauncherCommand, Option<Arc<Recall>>),
        cx: &mut Context<Self>,
    ) -> Result<(u64, u64), String> {
        // Admission includes file validation on the next worker. Do not
        // tear down an unrelated run to attempt it.
        if document.has_audio_bins()
            || self
                .server
                .as_ref()
                .and_then(|r| r.launcher.as_ref())
                .is_some_and(|h| h.audio_bin)
        {
            return Err("Stop the current performance before changing audio bin sessions.".into());
        }
        let powered = self.clips_status().is_some_and(|status| status.powered);
        self.stop();
        // Only a joining Score can be unpowered here, and Power would power it.
        let first = if powered {
            LauncherCommand::Power
        } else {
            command.clone()
        };
        let for_play = matches!(command, LauncherCommand::PlayScore);
        let owner = (cwd, host, launch_jar);
        let recall = if for_play {
            Some(recall.unwrap_or_else(|| Recall::new(Arc::new(|| true))))
        } else {
            recall
        };
        let first_recall = if powered { None } else { recall.clone() };
        let mut request =
            self.start_session(document, owner, (first, first_recall), for_play, cx)?;
        let handle = (self.server.as_mut())
            .and_then(|run| run.launcher.as_mut())
            .ok_or("There is no Clip performance.")?;
        if powered {
            // The worker takes it as soon as the new session is up.
            request = next_run();
            let job = Job {
                targets: None,
                recall: recall.clone(),
                id: request,
                command,
                observed_run: 0,
            };
            handle.check_health()?;
            (handle.requests.try_send(job))
                .map_err(|_| "The Clip performance could not be restarted.")?;
            handle.transport_request = Some(request);
        }
        if for_play && let Some(recall) = recall {
            handle.for_play = Some(PendingPlay {
                run: handle.latest.run,
                request,
                recall,
            });
        }
        Ok((handle.latest.run, request))
    }

    /// The run whose Score turned out unable to share it, once, unless Stop
    /// or the client has given the Play up.
    pub(crate) fn take_refused_score(&mut self) -> Option<(u64, crate::engine::Gate)> {
        let handle = self.server.as_mut()?.launcher.as_mut()?;
        handle.take_fallback()
    }

    pub(crate) fn score_refusal_pending_for(&self, run: u64, request: u64) -> bool {
        self.server
            .as_ref()
            .and_then(|server| server.launcher.as_ref())
            .is_some_and(|handle| {
                handle.latest.run == run
                    && handle.latest.score_refused.is_some()
                    && handle
                        .for_play
                        .as_ref()
                        .is_some_and(|play| play.run == run && play.request == request)
            })
    }

    /// Whether that refusal still waits to be acted on.
    pub(crate) fn score_refusal_pending(&self) -> bool {
        (self.server.as_ref())
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|h| h.for_play.is_some() && h.latest.score_refused.is_some())
    }

    /// What the worker publishes, all at once, when the Score cannot share.
    #[cfg(test)]
    pub(crate) fn publish_test_refusal(&mut self, reason: &str, document: &ProjectDocument) {
        let handle = self.server.as_mut().and_then(|s| s.launcher.as_mut());
        let Some(handle) = handle else { return };
        let request = handle.transport_request.expect("a Play on its way");
        let (parked, _, published) = test_handle(document, false, false, 48_000., 64, vec![]);
        let mut status = handle.latest.clone();
        status.state = parked.latest.state.clone();
        status.input = published.lock().unwrap().input.clone();
        status.score_refused = Some(reason.into());
        status.results = vec![Report::failed(request, reason.into()).result];
        *handle.published.lock().unwrap() = status;
    }

    #[cfg(test)]
    pub(crate) fn refuse_test_score(&mut self, reason: &str) {
        if let Some(handle) = self.server.as_mut().and_then(|s| s.launcher.as_mut()) {
            handle.latest.score_refused = Some(reason.into());
            if let Some(play) = &handle.for_play {
                handle.latest.results = vec![Report::failed(play.request, reason.into()).result];
            }
            if let Ok(mut published) = handle.published.lock() {
                published.score_refused = Some(reason.into());
                published.results.clone_from(&handle.latest.results);
            }
        }
    }

    /// End a session or pending preparation that is still running scripts of a
    /// kind that has just been taken back.
    pub(crate) fn end_revoked(&mut self, revoked: [bool; 4]) -> bool {
        let pending_uses = self.pending.is_some()
            && crate::script_permission::overlaps_revoked(self.pending_runs, revoked);
        let launcher_uses = (self.server.as_ref())
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| {
                !handle.ran.load(Ordering::Acquire)
                    && crate::script_permission::overlaps_revoked(handle.runs, revoked)
            });
        let mut apply_uses = false;
        self.machine_apply_cancels.retain(|(_, cancel, runs)| {
            if crate::script_permission::overlaps_revoked(*runs, revoked) {
                cancel.store(true, Ordering::Release);
                apply_uses = true;
                false
            } else {
                true
            }
        });
        let uses = pending_uses || launcher_uses;
        if uses {
            self.stop();
            self.fail(crate::script_permission::REVOKED.into());
        }
        uses || apply_uses
    }

    pub(crate) fn clips_active(&self) -> bool {
        self.clips_status().is_some()
    }

    /// Use the same startup capability as Handle::queue, even after project edits.
    pub(crate) fn audio_bin_active(&self) -> bool {
        self.server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .is_some_and(|handle| handle.audio_bin)
    }

    pub(crate) fn clips_status(&self) -> Option<&LauncherStatus> {
        let status = &self.server.as_ref()?.launcher.as_ref()?.latest;
        (!status.ordinary).then_some(status)
    }

    pub(in crate::engine) fn audition_transport(&self) -> Option<&blue_data::project::Transport> {
        Some(&self.server.as_ref()?.audition.as_ref()?.transport)
    }

    pub(crate) fn shared_score_beat(&self) -> Option<f64> {
        if let Some(audition) = &self.server.as_ref()?.audition {
            return self
                .elapsed()
                .map(|elapsed| audition.transport.bounded_playhead(elapsed).0);
        }
        let snapshot = self.clips_status()?.state.as_ref()?;
        snapshot.score_participating.then_some(snapshot.beat)
    }

    /// Try a shared launcher before admitting Score. Only an ineligible
    /// compilation or pre-publication capability refusal can fall back.
    pub(crate) fn start_score_with_clips(
        &mut self,
        prepared: (ProjectDocument, Arc<EnginePlan>, Runtime),
        bindings: (Option<EngineLiveState>, Option<SharedScore>),
        (cwd, host): (Option<&Path>, blue_host::Options),
        looping: bool,
        meters: Option<MeterLayout>,
        cx: &mut Context<Self>,
    ) {
        if self.active() {
            return;
        }
        let (document, plan, runtime) = prepared;
        if !plan.compiled_from(&document) || plan.revision != document.revision() {
            self.fail("The prepared Score belongs to another project revision.".into());
            cx.notify();
            return;
        }
        // Metering alone keeps the shared launcher. It reads the advisory
        // meter topic instead of the ordinary meter request.
        let writer = bindings
            .0
            .as_ref()
            .is_some_and(EngineLiveState::requires_ordinary_writer);
        // Never trade away a scheduled writer, automation or a loop. A dry
        // Mixer hint still has to pass the worker's exact catalog check.
        let try_mixer = writer
            && !looping
            && bindings.1.is_none()
            && plan.playback.mixer_gate_bindings.is_some()
            && plan
                .controls
                .iter()
                .all(|control| !control.manual_locked && control.automation.is_none());
        if document.has_audio_bins()
            || plan.playback.panner_bindings.is_some()
            || (!try_mixer
                && (writer
                    || !plan.controls.is_empty()
                    || plan.playback.mixer_gate_bindings.is_some()))
        {
            self.start_plan((None, plan, runtime), bindings, cwd, looping, meters, cx);
            return;
        }
        self.failed = false;
        self.reset_messages();
        let metering = meters.is_some();
        let bindings = (bindings.0, bindings.1, None);
        let (ordinary, live) =
            self.plan_request(plan, bindings, cwd, looping, meters, runtime.clone());
        let startup = Startup {
            runtime,
            metering,
            document,
            directory: cwd.map(Path::to_owned),
            host,
            for_play: false,
            ordinary: Some(ordinary),
            log: self.log.clone(),
            #[cfg(test)]
            capture_path: self.test_capture_path.clone(),
        };
        let compiled = Compiled::new(
            startup.document.document_id(),
            &startup.document.history_state(),
            cwd,
        );
        let transport = startup.document.clone();
        match startup.start(LauncherCommand::PlayScore, self.generation.clone()) {
            Ok((run, _)) => {
                self.compiled = Some(compiled);
                self.keep_transport(&transport);
                self.server = Some(run);
                self.live = live;
                self.monitor_run(cx);
            }
            Err(error) => self.fail(error.to_string()),
        }
        cx.notify();
    }

    /// `command_clips_for` with a command that can be given up.
    pub(crate) fn command_clips_recallable(
        &mut self,
        document: &ProjectDocument,
        owner: u64,
        command: LauncherCommand,
        recall: Arc<Recall>,
    ) -> Result<u64, String> {
        if let Some(handle) = (self.server.as_mut()).and_then(|run| run.launcher.as_mut()) {
            handle.recall = Some(recall);
        }
        let result = self.command_clips_for(document, owner, command);
        if let Some(handle) = (self.server.as_mut()).and_then(|run| run.launcher.as_mut()) {
            handle.recall = None;
        }
        result
    }

    /// A callback must carry the owner observed when it captured its intent.
    pub(crate) fn command_clips_for(
        &mut self,
        document: &ProjectDocument,
        owner: u64,
        command: LauncherCommand,
    ) -> Result<u64, String> {
        if self.pending.is_some() {
            return Err("Project Audio is yielding to audition.".into());
        }
        let run = self
            .server
            .as_mut()
            .ok_or("There is no Clip performance.")?;
        let handle = run
            .launcher
            .as_mut()
            .ok_or("There is no Clip performance.")?;
        if handle.latest.run != owner {
            return Err("The Clip performance was replaced.".into());
        }
        if let Some(live) = &self.live {
            live.queue().check()?;
        }
        let id = handle.queue(document, command)?;
        if let Some(worker) = &run.worker {
            worker.thread().unpark();
        }
        Ok(id)
    }
}

impl Startup {
    fn start(
        self,
        first: LauncherCommand,
        generation: Arc<Mutex<()>>,
    ) -> std::io::Result<(Run, u64)> {
        self.start_with_recall((first, None), generation)
    }

    fn start_with_recall(
        self,
        first: (LauncherCommand, Option<Arc<Recall>>),
        generation: Arc<Mutex<()>>,
    ) -> std::io::Result<(Run, u64)> {
        let (mut handle, pending, first_id) = channel_with_recall(&self.document, first);
        handle.audio_revoked = self.host.audio_revoked.clone();
        let needs = crate::script_permission::restart_needs(&self.document);
        handle.runs = [
            needs.javascript.is_some() && self.host.javascript,
            needs.java.is_some() && self.host.java.is_some(),
            needs.external.is_some() && self.host.external,
            needs.clojure.is_some()
                && self
                    .host
                    .java
                    .as_ref()
                    .is_some_and(|j| !j.clojure_dependencies.is_empty()),
        ];
        let ran = handle.ran.clone();
        let run = handle.latest.run;
        let published = handle.published.clone();
        let hand_over = HandOver {
            ready: handle.live_ready.clone(),
            unheard: handle.unheard.clone(),
        };
        let compiling = handle.compiling.clone();
        let cancelled = Arc::<AtomicBool>::default();
        let token = cancelled.clone();
        let refresh_channel = ClipRefreshChannel::new(cancelled.clone());
        if !self.document.has_audio_bins() || self.document.has_sound_object_loops() {
            handle.refresher = Some(ClipRefresher::spawn(refresh_channel.clone())?);
        }
        let current = Arc::<Mutex<Observation>>::default();
        let monitor = current.clone();
        let schedule = self
            .ordinary
            .as_ref()
            .and_then(|request| match &request.shared {
                Some(SharedRequest::Scheduled(_, schedule, _)) => Some(schedule.clone()),
                _ => None,
            });
        let (pause, pause_rx) = if self
            .ordinary
            .as_ref()
            .is_some_and(|request| request.shared.is_some())
        {
            let (handle, endpoint) = super::pause_channel(next_run());
            (Some(handle), Some(endpoint))
        } else {
            (None, None)
        };
        let worker = spawn_worker("blue-clip-launcher", generation, move || {
            self.perform(
                run,
                pending,
                published,
                hand_over,
                (compiling, ran),
                token,
                pause_rx,
                monitor,
                refresh_channel,
            )
        })?;
        Ok((
            Run {
                schedule,
                audition: None,
                launcher: Some(handle),
                pause,
                cancelled,
                current,
                worker: Some(worker),
                latest: Observation::default(),
            },
            first_id,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn perform(
        self,
        run: u64,
        pending: Receiver<Job>,
        published: Arc<Mutex<LauncherStatus>>,
        hand_over: HandOver,
        (compiling, ran): (Arc<AtomicBool>, Arc<AtomicBool>),
        token: Arc<AtomicBool>,
        pause: Option<super::PauseEndpoint>,
        observation: Arc<Mutex<Observation>>,
        refresh_channel: Arc<ClipRefreshChannel>,
    ) -> Result<(), String> {
        struct CancelOnDrop(Arc<ClipRefreshChannel>);
        impl Drop for CancelOnDrop {
            fn drop(&mut self) {
                self.0.cancel();
            }
        }
        let _cancel_refresher = CancelOnDrop(refresh_channel.clone());
        if token.load(Ordering::Acquire) {
            return Ok(());
        }
        #[cfg(test)]
        let null_capture = self.capture_path.is_some();
        #[cfg(not(test))]
        let null_capture = false;
        let attempt = (|| {
            // Scripts run here, under the launch permissions and this run's
            // cancellation.
            let mut options = self.host.clone();
            options.cancelled = token.clone();
            // Power remains an input session. Only an explicit launch
            // can authorize preparing the sample, never Score playback.
            let powered = published
                .lock()
                .map_err(|_| "Input observation failed.")?
                .powered;
            let mixer_score = self
                .ordinary
                .as_ref()
                .filter(|request| request.plan.playback.mixer_gate_bindings.is_some());
            let clips = if mixer_score.is_some() {
                // The ordinary compilation already used the project grants.
                // A second preparation must never invoke a host, even for a
                // script that appears only in a dormant bin.
                prepare_mixer_clips(&self.document, self.metering, &token)
                    .map(|(score, plan)| (score, plan, None))
            } else if powered && self.document.has_audio_bins() {
                Err("Stop Project Audio before launching an audio bin.".into())
            } else {
                blue_host::prepare_launcher(&self.document, self.metering, &options)
            };
            ran.store(true, Ordering::Release);
            if clips.is_err()
                && published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .powered
            {
                let (score, live_plan) = match self
                    .document
                    .prepare_scheduled_score_with(self.metering)
                {
                    Ok(score) => (score, None),
                    Err(reason) => {
                        let (score, plan) = self
                            .document
                            .prepare_live_input_plan_with(self.metering)
                            .map_err(|error| LauncherError::Unavailable(error.to_string()))?;
                        capture(
                            format!("Score join unavailable ({reason}). Powering input only.\n")
                                .as_bytes(),
                            self.log.clone(),
                        );
                        (score, Some(plan))
                    }
                };
                if self.document.has_launch_items()
                    && let Err(reason) = &clips
                {
                    capture(
                        format!("Clips unavailable. {reason}\n").as_bytes(),
                        self.log.clone(),
                    );
                }
                let live_only = live_plan.is_some();
                // Controls reach a shared Score too, not only an input pass.
                let live_plan =
                    live_plan.or_else(|| self.document.bind_launcher_plan(&score.startup).ok());
                let controls = match live_plan {
                    Some(plan) => {
                        let state = plan.live_state(&self.document).map_err(|e| e.to_string())?;
                        Some((Arc::new(plan), state))
                    }
                    None => None,
                };
                compiling.store(controls.is_some(), Ordering::Release);
                // A Score-only project can use the same participant queue as
                // a launcher. Publish its qualified events without inventing a
                // Track or Clip. A backend without Clip feedback can still
                // power input through its original scheduled procedure.
                // The session's startup declares the meter channels, so its
                // binding map is the layout the shared pass reads.
                let meters = self.shared_pass(score.startup.meter_binding_map.as_ref(), run);
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let endpoint = Endpoint::open(&self.runtime, &token, null_capture)?;
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let configure = || {
                    let config = self.session_config(&endpoint, token.clone(), meters.as_ref());
                    #[cfg(test)]
                    let config = {
                        let mut config = config;
                        config.capture_path = self.capture_path.clone();
                        config.paced_capture = config.capture_path.is_some();
                        config
                    };
                    config
                };
                if !live_only && !self.document.has_launch_items() {
                    let prepared = PreparedClipScore::from(score.clone());
                    let saved = prepared
                        .saved_loop(&self.document)
                        .map_err(|e| LauncherError::Unavailable(e.to_string()))?;
                    let attempt = perform(
                        (
                            prepared,
                            saved,
                            meters
                                .clone()
                                .map(|pass| Pass::new(pass, observation.clone())),
                            controls.as_ref().map(|(plan, state)| Controls {
                                plan: plan.clone(),
                                state: state.clone(),
                                routing: None,
                                inserts: None,
                                require_routing: false,
                                hand_over: hand_over.clone(),
                            }),
                            None,
                        ),
                        configure(),
                        (run, self.for_play),
                        &pending,
                        &published,
                        &token,
                        &self.log,
                        None,
                    );
                    match powered_admission(attempt, &token)? {
                        None => return Ok(()),
                        Some(reason) => capture(
                            format!("Score join unavailable ({reason}). Powering input only.\n")
                                .as_bytes(),
                            self.log.clone(),
                        ),
                    }
                }
                let mut live_bundle = controls
                    .map(|(plan, state)| (plan, state, crate::engine::live::Queue::default()));
                let prepare = |score: &ScheduledScore, plan: Option<&EnginePlan>| {
                    EngineSession::prepare_input_with_plan(configure(), score, plan, run)
                };
                let mut session =
                    match prepare(&score, live_bundle.as_ref().map(|(plan, ..)| plan.as_ref())) {
                        Ok(session) => session,
                        Err(error) => {
                            // Code of an effect that is off must not keep
                            // Project Audio from starting. The Score's own
                            // startup holds that code too.
                            let stubbed = live_bundle
                                .as_ref()
                                .filter(|_| {
                                    compile_rejected(&error) && !token.load(Ordering::Acquire)
                                })
                                .and_then(|(plan, ..)| plan.without_closed_effects());
                            let (Some(plan), Some((sounding, _, queue))) =
                                (stubbed, &mut live_bundle)
                            else {
                                return Err(error.to_string().into());
                            };
                            let mut without = score.clone();
                            sounding.stub_closed_effects(&mut without.startup.csd_text);
                            let session =
                                prepare(&without, Some(&plan)).map_err(|e| e.to_string())?;
                            *sounding = Arc::new(plan);
                            queue.left_out(sounding.clone());
                            session
                        }
                    };
                let mut meters = meters.map(|pass| Pass::new(pass, observation.clone()));
                let mut live_delivery = if let Some((plan, state, queue)) = live_bundle {
                    hand_over.publish(plan.clone(), state, queue.clone(), None)?;
                    Some((plan, queue, crate::engine::live::Delivery::default()))
                } else {
                    None
                };
                let port = published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .input
                    .clone();
                let mut input = if live_only {
                    Performer::live_only(
                        port,
                        LiveTargets::from_startup(&score.startup.midi_instrument_targets),
                    )
                } else {
                    Performer::new(port)
                };
                let mut failed = FailedEffects::default();
                let mut reports = VecDeque::new();
                let unshared = match &clips {
                    Err(reason) if self.document.has_launch_items() => {
                        format!("Clips are unavailable. {reason}")
                    }
                    _ => "The Score cannot share Project Audio.".into(),
                };
                if self.for_play {
                    refuse_score(&published, &unshared)?;
                }
                while !token.load(Ordering::Acquire) {
                    let mut state = session.state().map_err(|e| e.to_string())?;
                    if failed.observe(&state.output)
                        && let Some((_, queue, _)) = &live_delivery
                    {
                        queue.notify(blue_data::project::EFFECT_FAILED);
                    }
                    if !state.output.is_empty() {
                        capture(state.output.as_slice(), self.log.clone());
                    }
                    // A live-input session has no transport and renders
                    // for its whole life.
                    if let Some(pass) = &mut meters {
                        pass.observe_input(&mut state, &self.log);
                    }
                    if !state.running {
                        return Err("Project Audio stopped unexpectedly.".into());
                    }
                    if let Some((plan, queue, delivery)) = live_delivery.as_mut() {
                        delivery.flush(plan, queue, &mut session, &self.log)?;
                    }
                    input.pump(&mut session, &self.log)?;
                    match pending.try_recv() {
                        Ok(Job {
                            command: LauncherCommand::YieldAudition { token, reply },
                            ..
                        }) => {
                            if !token.load(Ordering::Acquire)
                                && live_delivery
                                    .as_ref()
                                    .is_none_or(|(_, queue, _)| !queue.has_pending())
                                && input.suspend_if_idle()
                            {
                                drop(session);
                                let _ = reply.try_send(true);
                                return Ok(());
                            }
                            let _ = reply.try_send(false);
                        }
                        // There is no Clip transport to take anything else.
                        Ok(job) => refuse_job(&published, &mut reports, job, &unshared)?,
                        Err(_) => {}
                    }
                    thread::park_timeout(Duration::from_millis(8));
                }
                return Ok(());
            }
            let (score, plan, media) = clips.map_err(LauncherError::Unavailable)?;
            let controls = if media.is_none() {
                let routing = if let Some(request) = mixer_score {
                    Some(score_routing(&self.document, &request.plan, &score, &plan)?)
                } else if self.ordinary.is_none() && !self.for_play {
                    shared_routing(&self.document, &score, &plan)?
                } else {
                    None
                };
                let state = plan.live_state(&self.document).map_err(|e| e.to_string())?;
                let inserts = if routing.is_some() {
                    shared_inserts(&self.document, &score, &plan)?
                } else {
                    None
                };
                Some(Controls {
                    inserts,
                    routing,
                    require_routing: mixer_score.is_some(),
                    plan: Arc::new(plan),
                    state,
                    hand_over: hand_over.clone(),
                })
            } else {
                compiling.store(false, Ordering::Release);
                None
            };
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(ordinary) = &self.ordinary {
                if score.start_beat != ordinary.plan.render_start {
                    return Err(LauncherError::Unavailable(
                        "Prepared Clips and Score have different render ranges.".into(),
                    ));
                }
                if score.events.is_empty() {
                    return Err(LauncherError::Unavailable(
                        "There are no eligible Score events for shared playback.".into(),
                    ));
                }
            }
            // The session's startup declares the meter channels, so its
            // binding map is the layout the shared pass reads.
            let meters = self.shared_pass(score.startup.meter_binding_map.as_ref(), run);
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let endpoint = Endpoint::open(&self.runtime, &token, null_capture)?;
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let config = self.session_config(&endpoint, token.clone(), meters.as_ref());
            #[cfg(test)]
            let config = capture_config(config, self.capture_path.clone());
            let saved = score
                .saved_loop(&self.document)
                .map_err(|e| LauncherError::Unavailable(e.to_string()))?;
            perform(
                (
                    score,
                    saved,
                    meters.map(|pass| Pass::new(pass, observation.clone())),
                    controls,
                    media,
                ),
                config,
                (run, self.for_play),
                &pending,
                &published,
                &token,
                &self.log,
                Some(refresh_channel.clone()),
            )
        })();
        // A refresh failure is never a capability refusal or normal Stop.
        refresh_channel.check()?;
        match (attempt, self.ordinary) {
            (Ok(()), _) => Ok(()),
            (Err(_), _) if token.load(Ordering::Acquire) => Ok(()),
            (Err(LauncherError::Unavailable(reason)), Some(ordinary)) => {
                capture(
                    format!("Shared Clips unavailable ({reason}). Playing the prepared Score.\n")
                        .as_bytes(),
                    self.log.clone(),
                );
                published
                    .lock()
                    .map_err(|_| "Clip observation failed")?
                    .ordinary = true;
                compiling.store(false, Ordering::Release);
                // The ordinary pass owns the run's meters from here on.
                observation
                    .lock()
                    .map_err(|_| "Playback observation failed")?
                    .meters = Metering::active(ordinary.meters.clone());
                ordinary.perform(token, pause, observation)
            }
            // Stay until Play has been moved elsewhere, answering meanwhile.
            (Err(LauncherError::Unavailable(reason)), None) if self.for_play => {
                refuse_score(&published, &reason).map_err(LauncherError::message)?;
                compiling.store(false, Ordering::Release);
                let mut reports = VecDeque::new();
                while !token.load(Ordering::Acquire) {
                    refresh_channel.check()?;
                    match pending.try_recv() {
                        Ok(job) => refuse_job(&published, &mut reports, job, &reason)
                            .map_err(LauncherError::message)?,
                        Err(TryRecvError::Disconnected) => break,
                        Err(TryRecvError::Empty) => thread::park_timeout(Duration::from_millis(16)),
                    }
                }
                Ok(())
            }
            (Err(error), _) => Err(error.message()),
        }
    }
}

impl Startup {
    /// A shared session reads meters from the advisory topic only, never
    /// through the ordinary meter manifest.
    fn session_config(
        &self,
        endpoint: &Endpoint,
        token: Arc<AtomicBool>,
        meters: Option<&MeterPass>,
    ) -> EngineConfig {
        let mut config = endpoint.configure(token, self.directory.clone(), None);
        config.shared_meters = meters.map(|pass| pass.manifest().to_owned());
        config
    }

    /// The session's startup declares the meter channels, so its binding map
    /// is the layout the shared pass reads.
    fn shared_pass(&self, bindings: Option<&MeterBindingMap>, run: u64) -> Option<MeterPass> {
        if !self.metering {
            return None;
        }
        crate::project::meter_layout(
            self.document.document_id().into(),
            self.document.revision(),
            &self.document,
            bindings?,
        )
        .map(|layout| MeterPass::new(layout, run))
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

#[cfg(test)]
fn channel(document: &ProjectDocument, command: LauncherCommand) -> (Handle, Receiver<Job>, u64) {
    channel_with_recall(document, (command, None))
}

fn channel_with_recall(
    document: &ProjectDocument,
    (command, recall): (LauncherCommand, Option<Arc<Recall>>),
) -> (Handle, Receiver<Job>, u64) {
    let latest = LauncherStatus {
        input: Port::for_document(document),
        powered: matches!(command, LauncherCommand::Power),
        document: document.document_id().into(),
        revision: document.revision(),
        run: next_run(),
        state: None,
        activations: Arc::default(),
        bindings: Arc::from([]),
        tracks: document.clips_snapshot().ok().map(|snapshot| {
            (snapshot.tracks.into_iter())
                .map(|track| (track.group_id, track.track_id))
                .collect()
        }),
        results: vec![],
        ordinary: false,
        supports_shared_audition: false,
        audition_active: false,
        startup_instruments: Arc::from([]),
        score_clock: None,
        score_end: None,
        score_refused: None,
        clip_notice: None,
        clips_waiting: false,
        clip_refresh_revision: document.revision(),
    };
    let (requests, worker) = sync_channel(REQUESTS);
    // A fresh queue always accepts its first command.
    let first_id = next_run();
    let _ = requests.try_send(Job {
        targets: None,
        recall,
        id: first_id,
        observed_run: 0,
        command,
    });
    (
        Handle {
            recall: None,
            requests,
            published: Arc::new(Mutex::new(latest.clone())),
            live_ready: Arc::default(),
            unheard: Arc::default(),
            compiling: Arc::new(AtomicBool::new(true)),
            audio_bin: document.has_audio_bins() && !latest.powered,
            audio_revoked: Arc::default(),
            latest,
            started: document.revision(),
            transport_request: None,
            park_after_request: false,
            for_play: None,
            left_out: None,
            runs: [false; 4],
            ran: Arc::default(),
            refresher: None,
            last_clip_notice: None,
            last_clips_waiting: false,
        },
        worker,
        first_id,
    )
}

#[cfg(test)]
fn capture_config(mut config: EngineConfig, path: Option<std::path::PathBuf>) -> EngineConfig {
    config.capture_path = path;
    config.paced_capture = config.capture_path.is_some();
    config
}

type SharedRouting = (Arc<LiveMixerRoutingStartup>, Arc<EngineLiveState>);

fn shared_routing(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<Option<SharedRouting>, String> {
    shared_layout(doc, plan, doc.prepare_shared_mixer_routing(score, plan))
}

fn shared_inserts(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<Option<SharedRouting>, String> {
    shared_layout(
        doc,
        plan,
        doc.prepare_shared_cold_mixer_routing(score, plan),
    )
}

fn shared_layout(
    doc: &ProjectDocument,
    plan: &EnginePlan,
    prepared: Result<LiveMixerRoutingStartup, blue_data::project::CompileError>,
) -> Result<Option<SharedRouting>, String> {
    let layout = match prepared {
        Ok(layout) => layout,
        Err(error) if error.is_live_state_unavailable() => return Err(error.to_string()),
        Err(_) => return Ok(None),
    };
    match layout.live_state(plan, doc) {
        Ok(state) => Ok(Some((Arc::new(layout), Arc::new(state)))),
        Err(blue_data::project::LiveControlError::StateUnavailable) => {
            Err("Shared Mixer controls unavailable.".into())
        }
        Err(_) => Ok(None),
    }
}

fn prepare_mixer_clips(
    doc: &ProjectDocument,
    metering: bool,
    token: &Arc<AtomicBool>,
) -> Result<(PreparedClipScore, EnginePlan), String> {
    doc.prepare_clips(
        metering,
        blue_data::project::ClipHost {
            cancelled: Some(token.clone()),
            ..Default::default()
        },
    )
    .map_err(|error| error.to_string())
}

/// Score-first may replace the prepared ordinary writer only with the same
/// manual controls and gate layout. The launcher owns independent gate memory
/// and its own sealed startup, including the final Mixer after every source.
fn score_routing(
    doc: &ProjectDocument,
    ordinary: &EnginePlan,
    score: &PreparedClipScore,
    plan: &EnginePlan,
) -> Result<SharedRouting, LauncherError> {
    let unavailable = || {
        LauncherError::Unavailable("The launcher cannot preserve the prepared Score Mixer.".into())
    };
    // Shared Score stops at the last event. Keep the ordinary writer
    // whenever it owns an additional release interval after that event.
    if doc.mixer_snapshot().extra_render_time != 0.
        || score.bounded
        || score.start_beat != 0.
        || ordinary.playback.meter_binding_map != score.startup.meter_binding_map
        || !ordinary.can_share_mixer_with_launcher(doc, plan)
    {
        return Err(unavailable());
    }
    shared_routing(doc, score, plan)?.ok_or_else(unavailable)
}

/// Only the compiler's definitive refusal is safe to retry with the original
/// Send-only companion. Keep its controls paired with the actual admission.
fn admit_shared_layout<T>(
    plain: &SharedRouting,
    inserts: Option<&SharedRouting>,
    cancelled: &AtomicBool,
    mut prepare: impl FnMut(&LiveMixerRoutingStartup) -> Result<T, EngineError>,
) -> (SharedRouting, Result<T, EngineError>) {
    if let Some(inserts) = inserts {
        match prepare(&inserts.0) {
            Err(EngineError::UnsupportedCapability(EngineError::SHARED_MIXER_COMPILE_REFUSAL))
                if !cancelled.load(Ordering::Acquire) => {}
            result => return (inserts.clone(), result),
        }
    }
    (plain.clone(), prepare(&plain.0))
}

/// The controls of a launcher startup, handed to the UI once it runs.
struct Controls {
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
            live.catch_up(unheard);
        }
        queue.check()?;
        *ready = Some(live);
        Ok(())
    }
}

/// A clip pass plays a whole project, so keys follow the instruments it
/// declared. A scheduled Score keeps the single voice it was checked for.
fn performer(port: Port, score: &PreparedClipScore) -> Performer {
    if score.clips.is_empty() {
        Performer::new(port)
    } else {
        Performer::live_only(
            port,
            LiveTargets::from_startup(&score.startup.midi_instrument_targets),
        )
    }
}

// perform only reports Unavailable on capability refusal during preparation.
// Never restart a failed or ambiguously completed performance.
fn powered_admission(
    result: Result<(), LauncherError>,
    cancelled: &AtomicBool,
) -> Result<Option<String>, LauncherError> {
    match result {
        Err(LauncherError::Unavailable(reason)) if !cancelled.load(Ordering::Acquire) => {
            Ok(Some(reason))
        }
        result => result.map(|_| None),
    }
}

/// What one launcher pass plays: score, saved loop, meters and controls.
type Performance = (
    PreparedClipScore,
    Option<(f64, f64)>,
    Option<Pass>,
    Option<Controls>,
    Option<blue_host::PreparedClipMedia>,
);

// Consumption retires the control packet, not its quantized reservation.
// Even a different Track's loop update advances the entire graph revision.
fn can_refresh_clips(state: &ClipSessionState) -> bool {
    !state.audition_active
        && !state.commands_in_flight
        && state.tracks.iter().all(|track| track.pending.is_none())
}

#[allow(clippy::too_many_arguments)]
fn perform(
    (score, saved_loop, mut meters, controls, media): Performance,
    config: EngineConfig,
    (run, for_play): (u64, bool),
    pending: &Receiver<Job>,
    published: &Mutex<LauncherStatus>,
    cancelled: &AtomicBool,
    log: &Log,
    refresh_channel: Option<Arc<ClipRefreshChannel>>,
) -> Result<(), LauncherError> {
    let mut status = published
        .lock()
        .map_err(|_| "Clip observation failed")?
        .clone();
    if score.document != status.document || score.revision != status.revision {
        return Err("The compiled Clip graph belongs to another project revision.".into());
    }
    status.bindings = score
        .clips
        .iter()
        .map(|clip| LauncherBinding {
            clip_id: clip.clip_id.clone(),
            track_key: clip.track_key,
            instance_id: clip.instance_id,
            retained_instances: Arc::from([]),
        })
        .collect();
    status.startup_instruments = startup_instruments(&score.startup.csd_text).into();
    status.score_end = (!score.events.is_empty()).then_some(score.end_beat);
    let no_score = (for_play && score.events.is_empty())
        .then_some("There are no eligible Score events for shared playback.");
    status.score_refused = no_score.map(str::to_owned);
    status.score_clock = score
        .tempo
        .first()
        .map(|point| (score.start_beat, 60. / point.bpm));
    let startup_timeout = config.request_timeout;
    let queue = crate::engine::live::Queue::default();
    let mut plan = controls.as_ref().map(|controls| controls.plan.clone());
    let prepare = |score: &PreparedClipScore, plan: Option<&EnginePlan>| {
        if let Some(media) = &media {
            EngineSession::prepare_audio_clip(config.clone(), media, run)
        } else {
            EngineSession::prepare_clips_with_plan(config.clone(), score, plan, run, saved_loop)
        }
    };
    let mut routing = controls.as_ref().and_then(|c| c.routing.clone());
    let mut admission = if let (Some(plain), Some(plan)) = (&routing, plan.as_deref()) {
        let inserts = controls.as_ref().and_then(|c| c.inserts.as_ref());
        let (admitted, result) = admit_shared_layout(plain, inserts, cancelled, |layout| {
            EngineSession::prepare_clips_with_routing(
                config.clone(),
                &score,
                plan,
                layout,
                run,
                saved_loop,
            )
        });
        routing = Some(admitted);
        match result {
            Err(EngineError::UnsupportedCapability(reason))
                if !cancelled.load(Ordering::Acquire) =>
            {
                // Score-first has an exact, already compiled fallback. Only
                // Power/Clips can negotiate a plain launcher instead.
                if controls.as_ref().is_some_and(|c| c.require_routing) {
                    return Err(LauncherError::Unavailable(reason.into()));
                }
                routing = None;
                prepare(&score, Some(plan))
            }
            result => result,
        }
    } else {
        prepare(&score, plan.as_deref())
    };
    // Code of an effect that is off must not keep the launcher from starting.
    if let Err(error) = &admission
        && routing.is_none()
        && compile_rejected(error)
        && !cancelled.load(Ordering::Acquire)
        && let Some(sounding) = &mut plan
        && let Some(without) = sounding.without_closed_effects()
    {
        let mut stubbed = score.clone();
        sounding.stub_closed_effects(&mut stubbed.startup.csd_text);
        admission = prepare(&stubbed, Some(&without));
        if admission.is_ok() {
            *sounding = Arc::new(without);
            queue.left_out(sounding.clone());
        }
    }
    let mut session = match admission {
        Ok(session) => session,
        Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
        Err(EngineError::UnsupportedCapability(reason)) => {
            return Err(LauncherError::Unavailable(reason.into()));
        }
        Err(error) => return Err(error.to_string().into()),
    };
    let refresh_channel =
        refresh_channel.filter(|_| media.is_none() || score.compiled_graph.is_some());
    status.supports_shared_audition =
        media.is_none() && session.supports_shared_audition().unwrap_or(false);
    let mut input = if media.is_none()
        && session
            .supports_managed_input()
            .map_err(|e| e.to_string())?
    {
        Some(performer(status.input.clone(), &score))
    } else if status.powered {
        return Err("Project Audio requires managed note input in Blue Engine.".into());
    } else {
        None
    };
    // Hand the UI the running controls. Edits made since the compile follow.
    let mut live = if let Some(controls) = controls {
        let plan = plan.unwrap_or(controls.plan);
        controls
            .hand_over
            .publish(plan.clone(), controls.state, queue.clone(), routing)?;
        Some((plan, crate::engine::live::Delivery::default()))
    } else {
        None
    };
    let mut failed = FailedEffects::default();
    let mut reports: VecDeque<Report> = VecDeque::new();
    let mut first = true;
    let mut score_first = false;
    let mut confirmation = None;
    let mut graph_state = if let Some(channel) = &refresh_channel
        && let Some(base) = ClipGraphBase::from_prepared(&score)
    {
        channel.set_engine_thread(thread::current());
        channel.install_base(Arc::new(base));
        Some(ClipGraphState::from_initial(&score))
    } else {
        None
    };
    let mut last_clip_notice: Option<String> = None;
    let mut launches = VecDeque::new();
    let mut retirement_since = None;
    let mut repoll_after_publish = false;
    let mut pending_refresh: Option<refresh::ClipRefreshPrepared> = None;
    while !cancelled.load(Ordering::Acquire) {
        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        queue.check()?;
        let (state, returns) = match session.observe_clips_with_meters() {
            Ok(state) => state,
            Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
            Err(error) => return Err(error.to_string().into()),
        };
        check_retirement(
            &mut retirement_since,
            state.commands_in_flight,
            Instant::now(),
            startup_timeout,
        )?;
        if live.is_some() && failed.observe(&state.output) {
            queue.notify(blue_data::project::EFFECT_FAILED);
        }
        if !state.output.is_empty() {
            capture(state.output.as_slice(), log.clone());
        }
        if let Some(pass) = &mut meters {
            pass.deliver(&state, returns.as_ref(), status.powered, log);
        }
        if let Some((plan, delivery)) = &mut live {
            delivery.flush(plan, &queue, &mut session, log)?;
        }
        if let Some(input) = &mut input {
            input.pump(&mut session, log)?;
        }
        observe(&mut reports, &state, log);
        if let Some(deadline) = confirmation {
            let report = reports.front().ok_or("Missing initial Clip request")?;
            if confirm_start(&report.result, state.run_token, Instant::now() < deadline)? {
                confirmation = None;
            }
        }
        if let Some(channel) = &refresh_channel {
            pending_refresh = channel.take_prepared().or_else(|| {
                pending_refresh
                    .take()
                    .filter(|item| channel.current(item.document_revision))
            });
            channel.check()?;
        }
        // Publication consumes the observation, even on refusal. On the
        // next poll, or while a Track is pending, keep the candidate
        // queued and let Stop and cancellation reach the engine below.
        if !std::mem::take(&mut repoll_after_publish)
            && confirmation.is_none()
            && can_refresh_clips(&state)
            && let Some(graph) = &mut graph_state
            && let Some(channel) = &refresh_channel
            && let Some(prepared) = pending_refresh.take()
            && channel.current(prepared.document_revision)
        {
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            if let Some(message) = prepared.failure {
                graph.record_publish_failure(message, prepared.batch, prepared.document_revision);
            } else {
                let plan = graph.plan_batch(&prepared.batch, &state);
                if let Some(candidate) = plan.candidate {
                    let score = candidate.score.clone();
                    // Planning can overlap a new edit. Never retry a fenced
                    // revision after it has been superseded.
                    queue.check()?;
                    match channel.try_publish(&prepared, || {
                        repoll_after_publish = true;
                        session.publish_clips_revision(score, None)
                    })? {
                        refresh::Publication::Superseded => {}
                        refresh::Publication::Applied => {
                            status.bindings = graph
                                .commit(candidate, plan.refusals, prepared.document_revision)
                                .into();
                        }
                        refresh::Publication::Rejected(DeliveryError::Fenced) => {
                            pending_refresh = Some(prepared);
                        }
                        refresh::Publication::Rejected(DeliveryError::Unresolved(_))
                            if cancelled.load(Ordering::Acquire) =>
                        {
                            return Ok(());
                        }
                        refresh::Publication::Rejected(DeliveryError::Unresolved(error)) => {
                            return Err(format!("{error} Start playback again.").into());
                        }
                        refresh::Publication::Rejected(_)
                            if !channel.current(prepared.document_revision) => {}
                        refresh::Publication::Rejected(error) => {
                            graph.set_refusals(plan.refusals, prepared.document_revision);
                            graph.record_publish_failure(
                                error.to_string(),
                                prepared.batch,
                                prepared.document_revision,
                            );
                        }
                    }
                } else if channel.current(prepared.document_revision) {
                    let no_refusals = plan.refusals.is_empty();
                    if no_refusals
                        && plan.over_limit.is_none()
                        && !channel.record_applied(&prepared.batch)
                    {
                        channel.check()?;
                        return Ok(());
                    }
                    graph.set_refusals(plan.refusals, prepared.document_revision);
                    if let Some(message) = plan.over_limit {
                        graph.record_publish_failure(
                            message,
                            prepared.batch,
                            prepared.document_revision,
                        );
                    }
                }
            }
            status.clip_notice = graph.clip_notice();
            status.clips_waiting = graph.waiting();
            status.clip_refresh_revision = graph.settled_revision();
            if status.clip_notice != last_clip_notice {
                if let Some(message) = &status.clip_notice
                    && let Ok(mut out) = log.lock()
                {
                    out.notice(message.clone());
                }
                last_clip_notice = status.clip_notice.clone();
            }
        }
        let score_finished = score_first
            && !status.powered
            && !state.audition_active
            && state.run_token > 1
            && state.transport == blue_host::engine::ScheduledTransport::Parked
            && !state.score_participating;
        status.audition_active = state.audition_active;
        status.results = reports.iter().map(|entry| entry.result.clone()).collect();
        status.observe_state(state);
        if repoll_after_publish {
            continue;
        }
        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        if cancelled.load(Ordering::Acquire) {
            return Ok(());
        }
        *published.lock().map_err(|_| "Clip observation failed")? = status.clone();
        if confirmation.is_some() {
            thread::park_timeout(Duration::from_millis(16));
            continue;
        }
        if score_finished {
            return session
                .stop()
                .map_err(|error| LauncherError::Failed(error.to_string()));
        }

        if let Some(channel) = &refresh_channel {
            channel.check()?;
        }
        queue.check()?;
        match next_command(
            pending,
            &mut launches,
            &mut reports,
            refresh_channel.as_deref(),
            &status,
        )? {
            Dispatch::Ready(job) => {
                queue.check()?;
                if cancelled.load(Ordering::Acquire) {
                    return Ok(());
                }
                if let Some(channel) = &refresh_channel {
                    channel.check()?;
                }
                if let LauncherCommand::YieldAudition { token, reply } = &job.command {
                    if !token.load(Ordering::Acquire)
                        && status.audition_fence() == Some((run, job.observed_run))
                        && !queue.has_pending()
                        && input.as_ref().is_some_and(Performer::suspend_if_idle)
                    {
                        drop(session);
                        let _ = reply.try_send(true);
                        return Ok(());
                    }
                    let _ = reply.try_send(false);
                    continue;
                }
                if let LauncherCommand::Audition(score) = job.command {
                    let report = match session.start_shared_audition(&score) {
                        Ok(_) => {
                            status.audition_active = true;
                            Report::applied(job.id)
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if let Ok(mut out) = log.lock() {
                                out.notice(message.clone());
                            }
                            if fatal_audition_error(&error) {
                                return Err(format!("{message} Start playback again.").into());
                            }
                            Report::failed(job.id, message)
                        }
                    };
                    push_report(&mut reports, report)?;
                    continue;
                }
                if matches!(job.command, LauncherCommand::StopAudition)
                    || (matches!(job.command, LauncherCommand::Park) && status.audition_active)
                {
                    let report = match session.stop_shared_audition() {
                        Ok(()) => {
                            status.audition_active = false;
                            Report::applied(job.id)
                        }
                        Err(error) => {
                            let message = error.to_string();
                            if let Ok(mut out) = log.lock() {
                                out.notice(message.clone());
                            }
                            if fatal_audition_error(&error) {
                                return Err(format!("{message} Start playback again.").into());
                            }
                            Report::failed(job.id, message)
                        }
                    };
                    push_report(&mut reports, report)?;
                    continue;
                }
                let initial = std::mem::take(&mut first);
                if initial && matches!(job.command, LauncherCommand::Power) {
                    continue;
                }
                if matches!(job.command, LauncherCommand::PlayScore)
                    && let Some(reason) = no_score
                {
                    push_report(&mut reports, Report::failed(job.id, reason.into()))?;
                    continue;
                }
                queue.check()?;
                if job.recall.as_ref().is_some_and(|recall| !recall.send()) {
                    let mut report = Report::applied(job.id);
                    report.result.code = ClipResultCode::Cancelled;
                    push_report(&mut reports, report)?;
                    continue;
                }
                if initial {
                    score_first = matches!(job.command, LauncherCommand::PlayScore);
                }
                let result = if status
                    .state
                    .as_ref()
                    .is_some_and(|s| s.run_token == job.observed_run)
                {
                    submit(
                        &mut session,
                        &status,
                        &reports,
                        graph_state.as_ref(),
                        &job.command,
                    )
                } else {
                    Err(DeliveryError::Fenced)
                };
                let report = match result {
                    Ok(ticket) => {
                        if initial {
                            confirmation = Some(Instant::now() + startup_timeout);
                        }
                        Report::submitted(job.id, ticket)
                    }
                    Err(DeliveryError::Unresolved(_)) if cancelled.load(Ordering::Acquire) => {
                        return Ok(());
                    }
                    Err(DeliveryError::Unresolved(error)) => {
                        return Err(format!("{error} Start playback again.").into());
                    }
                    Err(error) if initial => {
                        return Err(error.to_string().into());
                    }
                    Err(error) => {
                        let message = error.to_string();
                        log.lock()
                            .map_err(|_| "Clip diagnostics failed")?
                            .notice(message.clone());
                        Report::failed(job.id, message)
                    }
                };
                push_report(&mut reports, report)?;
            }
            Dispatch::Idle => thread::park_timeout(Duration::from_millis(16)),
            Dispatch::Deferred => continue,
            Dispatch::Disconnected => break,
        }
    }
    if let Some(channel) = &refresh_channel {
        channel.check()?;
    }
    // Session drop joins and reaps the performer before releasing generation.
    Ok(())
}

// A responsive IPC peer need not have a functioning audio thread. Bound
// the entire wait, including otherwise successful polls, then reap the pass.
fn check_retirement(
    since: &mut Option<Instant>,
    in_flight: bool,
    now: Instant,
    timeout: Duration,
) -> Result<(), LauncherError> {
    if !in_flight {
        *since = None;
    } else if now.duration_since(*since.get_or_insert(now)) >= timeout {
        return Err("Blue Engine did not consume a Clip command. Start playback again.".into());
    }
    Ok(())
}

enum Dispatch {
    Ready(Job),
    Deferred,
    Idle,
    Disconnected,
}

struct DeferredLaunch {
    job: Job,
    // A Track Stop may arrive before newly authored or moved clips have
    // bindings. Resolve intersections only against the accepted graph.
    stopped_tracks: std::collections::BTreeSet<u32>,
}

impl DeferredLaunch {
    fn stopped(&self, status: &LauncherStatus) -> bool {
        let LauncherCommand::Scene { changes, .. } = &self.job.command else {
            return false;
        };
        changes.iter().any(|change| match change {
            LauncherChange::Play { clip_id, .. } => status.bindings.iter().any(|binding| {
                binding.clip_id == *clip_id && self.stopped_tracks.contains(&binding.track_key)
            }),
            LauncherChange::Stop(track) => self.stopped_tracks.contains(track),
        })
    }
}

fn cancel_launch(reports: &mut VecDeque<Report>, id: u64) -> Result<(), LauncherError> {
    let mut report = Report::applied(id);
    report.result.code = ClipResultCode::Cancelled;
    push_report(reports, report)
}

/// Hold only launches until the engine has accepted (or refused) the edited
/// graph. Keep polling the engine and servicing Stop even during fenced retries.
fn next_command(
    pending: &Receiver<Job>,
    launches: &mut VecDeque<DeferredLaunch>,
    reports: &mut VecDeque<Report>,
    refresh: Option<&ClipRefreshChannel>,
    status: &LauncherStatus,
) -> Result<Dispatch, LauncherError> {
    // Admission can precede the first snapshot showing the new pending
    // or applied members. Keep the inbox intact until that audio boundary.
    // Retirement does not wait for a quantized crossing.
    if status
        .state
        .as_ref()
        .is_some_and(|state| state.commands_in_flight)
    {
        return Ok(Dispatch::Idle);
    }
    let waiting =
        || refresh.is_some_and(|channel| channel.requested() > status.clip_refresh_revision);
    if let Some(launch) = launches.pop_front_if(|launch| {
        refresh.is_some_and(|channel| channel.cancelled_launch(launch.job.id))
    }) {
        cancel_launch(reports, launch.job.id)?;
        return Ok(Dispatch::Deferred);
    }
    // Stop may have queued during synchronous publication. Inspect the inbox
    // before releasing any deferred launch, adding later plays to the tail.
    let job = match pending.try_recv() {
        Ok(job) => job,
        Err(TryRecvError::Empty) => {
            if !waiting()
                && let Some(launch) = launches.pop_front()
            {
                if launch.job.stale_targets(status) || launch.stopped(status) {
                    cancel_launch(reports, launch.job.id)?;
                    return Ok(Dispatch::Deferred);
                }
                return Ok(Dispatch::Ready(launch.job));
            }
            return Ok(Dispatch::Idle);
        }
        Err(TryRecvError::Disconnected) => return Ok(Dispatch::Disconnected),
    };
    // The worker can be ahead of the last GPUI poll. Never let an old
    // Stop mark or remove another request before checking its ownership.
    if job.stale_targets(status) {
        cancel_launch(reports, job.id)?;
        return Ok(Dispatch::Deferred);
    }
    if matches!(&job.command, LauncherCommand::Scene { changes, .. }
        if changes.iter().any(|change| matches!(change, LauncherChange::Play { .. })))
        // A Play and its Stop can both enter the inbox during a synchronous
        // publish. Drain controls before releasing even the first such Play.
        && refresh.is_some()
    {
        if launches.len() == REQUESTS {
            push_report(
                reports,
                Report::failed(job.id, "Too many Clip launches waiting for edits.".into()),
            )?;
        } else {
            launches.push_back(DeferredLaunch {
                job,
                stopped_tracks: Default::default(),
            });
        }
        return Ok(Dispatch::Deferred);
    }
    // Commands that silence a pending launch must not be overtaken by it later.
    for index in (0..launches.len()).rev() {
        let prior = &mut launches[index];
        let cancels = match &job.command {
            LauncherCommand::Park | LauncherCommand::StopAll(_) => true,
            LauncherCommand::StopClip(id) => {
                matches!(&prior.job.command, LauncherCommand::Scene { changes, .. }
                if changes.iter().any(|change| matches!(change, LauncherChange::Play { clip_id, .. } if clip_id == id)))
            }
            LauncherCommand::Scene { changes, .. } => {
                for change in changes {
                    if let LauncherChange::Stop(track) = change {
                        prior.stopped_tracks.insert(*track);
                    }
                }
                false
            }
            _ => false,
        };
        if cancels {
            cancel_launch(reports, prior.job.id)?;
            launches.remove(index);
        }
    }
    Ok(Dispatch::Ready(job))
}

fn refuse_score(published: &Mutex<LauncherStatus>, reason: &str) -> Result<(), LauncherError> {
    let mut status = published.lock().map_err(|_| "Clip observation failed")?;
    status.score_refused = Some(reason.to_owned());
    Ok(())
}

/// Answer a job that this session cannot carry out.
fn refuse_job(
    published: &Mutex<LauncherStatus>,
    reports: &mut VecDeque<Report>,
    job: Job,
    reason: &str,
) -> Result<(), LauncherError> {
    let report = match job.command {
        // Input is already powered.
        LauncherCommand::Power => Report::applied(job.id),
        _ if job.recall.as_ref().is_some_and(|recall| !recall.wanted()) => {
            let mut report = Report::applied(job.id);
            report.result.code = ClipResultCode::Cancelled;
            report
        }
        _ => Report::failed(job.id, reason.to_owned()),
    };
    push_report(reports, report)?;
    let mut status = published.lock().map_err(|_| "Clip observation failed")?;
    status.results = reports.iter().map(|entry| entry.result.clone()).collect();
    Ok(())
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

struct Report {
    ticket: Option<ClipTicket>,
    result: LauncherResult,
}

impl Report {
    fn submitted(request: u64, ticket: ClipTicket) -> Self {
        Self {
            ticket: Some(ticket),
            result: LauncherResult {
                request,
                native_id: Some(ticket.id()),
                code: ClipResultCode::Reserved,
                message: None,
            },
        }
    }

    fn applied(request: u64) -> Self {
        Self {
            ticket: None,
            result: LauncherResult {
                request,
                native_id: None,
                code: ClipResultCode::Applied,
                message: None,
            },
        }
    }

    fn failed(request: u64, message: String) -> Self {
        Self {
            ticket: None,
            result: LauncherResult {
                request,
                native_id: None,
                code: ClipResultCode::Rejected,
                message: Some(message),
            },
        }
    }
}

fn push_report(reports: &mut VecDeque<Report>, report: Report) -> Result<(), LauncherError> {
    if reports.len() == REPORTS
        && let Some(index) = reports.iter().position(|entry| finished(entry.result.code))
    {
        reports.remove(index);
    }
    if reports.len() == REPORTS {
        return Err("Too many unsettled Clip requests. Start playback again.".into());
    }
    reports.push_back(report);
    Ok(())
}

fn finished(code: ClipResultCode) -> bool {
    !matches!(code, ClipResultCode::Reserved | ClipResultCode::Ready)
}

fn fatal_audition_error(error: &EngineError) -> bool {
    !matches!(
        error,
        EngineError::InvalidInput(_)
            | EngineError::UnsupportedCapability(_)
            | EngineError::Rejected { .. }
    )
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

fn startup_instruments(csd: &str) -> Vec<u32> {
    let body = csd
        .split_once("<CsInstruments>")
        .map(|(_, rest)| rest)
        .unwrap_or(csd);
    let body = body
        .split_once("</CsInstruments>")
        .map(|(orc, _)| orc)
        .unwrap_or(body);
    let mut ids = Vec::new();
    for line in body.lines() {
        let code = line.split(';').next().unwrap_or("").trim();
        let Some(rest) = code.strip_prefix("instr") else {
            continue;
        };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        for token in rest.split(',') {
            if let Ok(id) = token.trim().parse::<u32>()
                && id > 0
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    ids.sort_unstable();
    ids
}

fn observe(reports: &mut VecDeque<Report>, state: &ClipSessionState, log: &Log) {
    for entry in reports
        .iter_mut()
        .filter(|entry| !finished(entry.result.code))
    {
        let Some(id) = entry.result.native_id else {
            continue;
        };
        let proof = state
            .effects
            .iter()
            .map(|effect| &effect.receipt)
            .chain(&state.results)
            .find(|proof| proof.command_id == id);
        if let Some(proof) = proof {
            entry.result.code = proof.code;
            if matches!(
                proof.code,
                ClipResultCode::Missed
                    | ClipResultCode::Rejected
                    | ClipResultCode::Stale
                    | ClipResultCode::Expired
                    | ClipResultCode::Unavailable
            ) {
                let message = format!("Clip request {}: {:?}.", entry.result.request, proof.code);
                if let Ok(mut output) = log.lock() {
                    output.notice(message.clone());
                }
                entry.result.message = Some(message);
            }
        }
    }
}

fn submit(
    session: &mut EngineSession,
    status: &LauncherStatus,
    reports: &VecDeque<Report>,
    graph: Option<&ClipGraphState>,
    command: &LauncherCommand,
) -> Result<ClipTicket, DeliveryError> {
    let observed = || status.state.clone().ok_or(DeliveryError::Fenced);
    let bind = |id: &str| {
        status
            .bindings
            .iter()
            .find(|binding| binding.clip_id == id)
            .ok_or_else(|| {
                DeliveryError::InvalidInput(format!(
                    "Clip {id} is unavailable in this performance. Play again to hear it."
                ))
            })
    };
    match command {
        LauncherCommand::Scene { changes, grid } => {
            let changes = changes
                .iter()
                .map(|change| match change {
                    LauncherChange::Play { clip_id, entry } => {
                        if let Some(reason) = graph.and_then(|g| g.launch_refusal(clip_id)) {
                            return Err(DeliveryError::InvalidInput(reason.to_owned()));
                        }
                        let LauncherBinding {
                            track_key,
                            instance_id,
                            ..
                        } = bind(clip_id)?;
                        Ok(ClipChange {
                            track_key: *track_key,
                            source: ClipSource::Clip(*instance_id),
                            entry: *entry,
                        })
                    }
                    LauncherChange::Stop(track_key) => Ok(ClipChange {
                        track_key: *track_key,
                        source: ClipSource::Stopped,
                        entry: ClipEntry::FromStart,
                    }),
                })
                .collect::<Result<Vec<_>, DeliveryError>>()?;
            session.reserve_observed_clip_changes(changes, *grid, observed()?)
        }
        LauncherCommand::StopClip(id) => {
            if let Some((track_key, instance_id)) = graph
                .zip(status.state.as_deref())
                .and_then(|(graph, state)| graph.sounding_instance_for(id, state))
            {
                session.stop_observed_clip(track_key, instance_id, observed()?)
            } else {
                let binding = bind(id)?;
                session.stop_observed_clip(binding.track_key, binding.instance_id, observed()?)
            }
        }
        LauncherCommand::StopAll(grid) => session.stop_all_clips(*grid),
        LauncherCommand::Power
        | LauncherCommand::YieldAudition { .. }
        | LauncherCommand::Audition(_)
        | LauncherCommand::StopAudition => Err(DeliveryError::Fenced),
        LauncherCommand::PlayScore => session.play_shared_score(),
        LauncherCommand::Pause | LauncherCommand::Resume | LauncherCommand::Park => {
            let run = status
                .state
                .as_ref()
                .ok_or(DeliveryError::Fenced)?
                .run_token;
            match command {
                LauncherCommand::Pause => session.pause_shared_score(run),
                LauncherCommand::Resume => session.resume_shared_score(run),
                _ => session.park_shared_score(run),
            }
        }
        LauncherCommand::Return(tracks, grid) => session.reserve_observed_clip_changes(
            tracks
                .iter()
                .map(|&track_key| ClipChange {
                    track_key,
                    source: ClipSource::Score,
                    entry: ClipEntry::FromStart,
                })
                .collect(),
            *grid,
            observed()?,
        ),
        LauncherCommand::Seek(beat) => session.seek_shared_score(*beat),
        LauncherCommand::Loop(range) => session.set_shared_loop(*range),
        LauncherCommand::Cancel(request) | LauncherCommand::CancelTrack(request, _) => {
            let ticket = reports
                .iter()
                .find(|entry| entry.result.request == *request && !finished(entry.result.code))
                .and_then(|entry| entry.ticket)
                .ok_or(DeliveryError::Fenced)?;
            if let LauncherCommand::CancelTrack(_, track) = command {
                session.cancel_clip_track(&ticket, *track)
            } else {
                session.cancel_clips(&ticket)
            }
        }
    }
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
mod tests {
    use super::*;

    const FIXTURE: &str =
        include_str!("../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");

    fn document() -> ProjectDocument {
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(FIXTURE, "launcher.blue", "launcher-worker");
        assert!(loaded.ok, "{loaded:?}");
        doc
    }

    fn pending_play(recall: Arc<Recall>) -> (Handle, Job) {
        let (mut handle, jobs, request) = channel_with_recall(
            &document(),
            (LauncherCommand::PlayScore, Some(recall.clone())),
        );
        handle.for_play = Some(PendingPlay {
            run: handle.latest.run,
            request,
            recall,
        });
        (handle, jobs.try_recv().unwrap())
    }

    #[test]
    fn a_failed_refresh_disallows_cached_refusal_and_new_commands() {
        let recall = Recall::new(Arc::new(|| true));
        let (mut handle, job) = pending_play(recall.clone());
        let channel = ClipRefreshChannel::new(Arc::default());
        handle.refresher = Some(ClipRefresher::spawn(channel).unwrap());
        refuse_score(&handle.published, "no events").unwrap();
        refuse_job(&handle.published, &mut VecDeque::new(), job, "no events").unwrap();
        handle.refresh();
        assert!(handle.check_health().is_ok());
        handle.refresher.as_ref().unwrap().fail();
        assert!(handle.take_fallback().is_none());
        assert!(recall.recall());
        assert!(
            handle
                .queue(&document(), LauncherCommand::PlayScore)
                .unwrap_err()
                .contains("Clip refresh failed")
        );
    }

    #[test]
    fn only_an_unsent_matching_refusal_can_claim_fallback_once() {
        let recall = Recall::new(Arc::new(|| true));
        let (mut handle, job) = pending_play(recall.clone());
        let run = handle.latest.run;
        let request = job.id;
        refuse_score(&handle.published, "no events").unwrap();
        handle.refresh();
        assert!(handle.take_fallback().is_none());
        handle
            .latest
            .results
            .push(Report::failed(next_run(), "unrelated".into()).result);
        assert!(handle.take_fallback().is_none());

        let mut reports = VecDeque::new();
        refuse_job(&handle.published, &mut reports, job, "no events").unwrap();
        handle.published.lock().unwrap().run = next_run();
        handle.refresh();
        assert_eq!(handle.latest.run, run);
        assert!(handle.take_fallback().is_none());
        handle.published.lock().unwrap().run = run;
        handle.refresh();
        let (claimed, gate) = handle.take_fallback().unwrap();
        assert_eq!(claimed, run);
        assert!(Arc::ptr_eq(&gate, &recall.gate));
        assert!(recall.matches_fallback(run, request));
        assert!(!recall.matches_fallback(run, request + 1));
        assert!(!recall.matches_fallback(run + 1, request));
        assert!(handle.take_fallback().is_none());
        assert!(!recall.send());
        assert!(!recall.recall());
    }

    #[test]
    fn a_worker_fault_after_dispatch_cannot_reopen_the_command() {
        let recall = Recall::new(Arc::new(|| true));
        let (mut handle, job) = pending_play(recall.clone());
        let request = job.id;
        let worker = job.recall.unwrap();
        assert!(
            thread::spawn(move || {
                assert!(worker.send());
                panic!("lost launcher reply");
            })
            .join()
            .is_err()
        );
        assert!(!recall.recall());
        assert!(!recall.send());
        handle.latest.score_refused = Some("late refusal".into());
        handle.latest.results = vec![Report::failed(request, "late refusal".into()).result];
        assert!(handle.take_fallback().is_none());
        assert!(!recall.matches_fallback(handle.latest.run, request));
    }

    #[test]
    fn poisoned_permission_or_status_never_authorizes_a_dispatch() {
        let permission = Arc::new(Mutex::new(true));
        let guard = permission.clone();
        let recall = Recall::new(Arc::new(move || guard.lock().is_ok_and(|p| *p)));
        assert!(
            thread::spawn(move || {
                let _permission = permission.lock().unwrap();
                panic!("permission unavailable");
            })
            .join()
            .is_err()
        );
        assert!(!recall.send());
        assert!(recall.recall());

        let recall = Recall::new(Arc::new(|| true));
        let (mut handle, job) = pending_play(recall.clone());
        refuse_score(&handle.published, "no events").unwrap();
        refuse_job(&handle.published, &mut VecDeque::new(), job, "no events").unwrap();
        handle.refresh();
        let published = handle.published.clone();
        assert!(
            thread::spawn(move || {
                let _status = published.lock().unwrap();
                panic!("failed publication");
            })
            .join()
            .is_err()
        );
        assert!(handle.take_fallback().is_none());
        assert!(handle.for_play.is_none());
        assert!(!recall.send());
        assert!(recall.recall());
    }

    #[test]
    fn an_acknowledged_join_or_prior_cancellation_precludes_fallback() {
        for applied in [true, false] {
            let recall = Recall::new(Arc::new(|| true));
            let (mut handle, job) = pending_play(recall.clone());
            handle.latest.score_refused = Some("unrelated refusal".into());
            handle.latest.results = if applied {
                vec![Report::applied(job.id).result]
            } else {
                assert!(recall.recall());
                vec![Report::failed(job.id, "no events".into()).result]
            };
            assert!(handle.take_fallback().is_none());
            assert!(handle.for_play.is_none());
        }
    }

    #[test]
    fn a_session_without_a_clip_transport_answers_every_job() {
        let published = Mutex::new(channel(&document(), LauncherCommand::Power).0.latest);
        let mut reports = VecDeque::new();
        let jobs = [launch(), LauncherCommand::PlayScore, LauncherCommand::Power];
        for (id, command) in (1..).zip(jobs) {
            let job = Job {
                targets: None,
                recall: None,
                id,
                observed_run: 0,
                command,
            };
            refuse_job(&published, &mut reports, job, "No Clips.").unwrap();
        }
        let results = published.lock().unwrap().results.clone();
        let codes: Vec<_> = results.iter().map(|r| (r.request, r.code)).collect();
        assert_eq!(
            codes,
            [
                (1, ClipResultCode::Rejected),
                (2, ClipResultCode::Rejected),
                (3, ClipResultCode::Applied),
            ]
        );
        assert_eq!(results[0].message.as_deref(), Some("No Clips."));
    }

    fn launch() -> LauncherCommand {
        LauncherCommand::Scene {
            changes: vec![LauncherChange::Play {
                clip_id: "low".into(),
                entry: ClipEntry::FromStart,
            }],
            grid: ClipGrid::Immediate,
        }
    }

    fn observe_run(handle: &mut Handle, run_token: u64) {
        handle.latest.state = Some(Arc::new(ClipSessionState {
            frame: 0,
            run_token,
            beat: 0.,
            pass: 0,
            applied_revision: handle.latest.revision,
            applied_wire_revision: u64::from(handle.latest.revision) + 1,
            limits: blue_host::engine::ClipLimits::default(),
            retained_clips: vec![],
            commands_in_flight: false,
            sample_rate: 48_000.,
            ksmps: 64,
            transport: blue_host::engine::ScheduledTransport::Parked,
            score_participating: false,
            audition_active: false,
            loop_range: None,
            tracks: vec![],
            results: vec![],
            effects: vec![],
            output: vec![],
            meters: None,
            meters_unavailable: false,
        }));
    }

    #[test]
    fn retirement_timeout_spans_successful_polls_but_not_quantized_waits() {
        let mut since = None;
        let start = Instant::now();
        let bound = Duration::from_secs(2);
        let mut poll =
            |ms, busy| check_retirement(&mut since, busy, start + Duration::from_millis(ms), bound);
        assert!(poll(0, true).is_ok());
        assert!(poll(1900, true).is_ok());
        assert!(poll(1999, false).is_ok());
        assert!(poll(5000, false).is_ok());
        assert!(poll(5010, true).is_ok());
        assert!(poll(7009, true).is_ok());
        assert!(poll(7010, true).is_err());
    }

    #[test]
    fn worker_waits_for_consumption_before_a_fast_stop_or_cancellation() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 1);
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.transport = ScheduledTransport::Playing;
        state.tracks.push(blue_host::engine::ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(11),
            pending: None,
            phase_frames: None,
        });
        handle.latest.bindings = Arc::from([LauncherBinding {
            clip_id: "low".into(),
            track_key: 1,
            instance_id: 11,
            retained_instances: Arc::from([]),
        }]);
        let old = handle
            .queue(&doc, LauncherCommand::StopClip("low".into()))
            .unwrap();
        let mut reports = VecDeque::new();
        let mut launches = VecDeque::new();
        let mut worker = handle.latest.clone();
        observe_run(&mut handle, 1);
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.transport = ScheduledTransport::Playing;
        state.tracks = worker.state.as_ref().unwrap().tracks.clone();
        state.commands_in_flight = true;
        let next = |reports: &mut VecDeque<Report>,
                    launches: &mut VecDeque<DeferredLaunch>,
                    status: &LauncherStatus| {
            next_command(&pending, launches, reports, None, status).unwrap()
        };
        assert!(matches!(
            next(&mut reports, &mut launches, &handle.latest),
            Dispatch::Idle
        ));
        assert!(reports.is_empty());
        Arc::make_mut(&mut worker.activations).insert(1, (64, 1));
        assert!(matches!(
            next(&mut reports, &mut launches, &worker),
            Dispatch::Deferred
        ));
        assert_eq!(reports[0].result.request, old);
        assert_eq!(reports[0].result.code, ClipResultCode::Cancelled);

        // A pending launch on another Track is not an unconsumed command.
        handle.latest.activations = worker.activations.clone();
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.commands_in_flight = false;
        state.tracks.push(blue_host::engine::ClipTrackState {
            track_key: 2,
            source: ClipSource::Score,
            pending: Some(blue_host::engine::ClipPending {
                command_id: 22,
                source: ClipSource::Clip(12),
                crossing: None,
            }),
            phase_frames: None,
        });
        handle.latest.results.push(LauncherResult {
            request: 9,
            native_id: Some(22),
            code: ClipResultCode::Reserved,
            message: None,
        });
        let stop = handle
            .queue(&doc, LauncherCommand::StopClip("low".into()))
            .unwrap();
        let cancel = handle
            .queue(&doc, LauncherCommand::CancelTrack(9, 2))
            .unwrap();
        for expected in [stop, cancel] {
            assert!(
                matches!(next(&mut reports, &mut launches, &handle.latest), Dispatch::Ready(job) if job.id == expected)
            );
        }
    }

    #[test]
    fn worker_checks_activations_before_stopping_or_releasing_a_deferred_scene() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 1);
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.transport = ScheduledTransport::Playing;
        state.tracks.push(blue_host::engine::ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(11),
            pending: None,
            phase_frames: None,
        });
        handle.latest.bindings = Arc::from([LauncherBinding {
            clip_id: "low".into(),
            track_key: 1,
            instance_id: 11,
            retained_instances: Arc::from([]),
        }]);
        let mut worker = handle.latest.clone();
        let refresh = ClipRefreshChannel::new(Arc::default());
        let mut launches = VecDeque::new();
        let mut reports = VecDeque::new();
        let next = |launches: &mut VecDeque<DeferredLaunch>,
                    reports: &mut VecDeque<Report>,
                    status: &LauncherStatus| {
            next_command(&pending, launches, reports, Some(&refresh), status).unwrap()
        };
        // First defer on the old activation, then let only the worker observe a relaunch.
        let old = handle.queue(&doc, launch()).unwrap();
        assert!(matches!(
            next(&mut launches, &mut reports, &worker),
            Dispatch::Deferred
        ));
        Arc::make_mut(&mut worker.activations).insert(1, (128, 0));
        assert!(matches!(
            next(&mut launches, &mut reports, &worker),
            Dispatch::Deferred
        ));
        assert_eq!(reports.back().unwrap().result.request, old);
        assert!(launches.is_empty());

        // An older panel cannot remove or mark a newer deferred launch.
        let stale = handle.latest.clone();
        handle.latest = worker.clone();
        let fresh = handle.queue(&doc, launch()).unwrap();
        assert!(matches!(
            next(&mut launches, &mut reports, &worker),
            Dispatch::Deferred
        ));
        handle.latest = stale;
        for command in [
            LauncherCommand::StopClip("low".into()),
            LauncherCommand::Scene {
                changes: vec![LauncherChange::Stop(1)],
                grid: ClipGrid::Immediate,
            },
            launch(),
            LauncherCommand::Return(vec![1], ClipGrid::Immediate),
        ] {
            let id = handle.queue(&doc, command).unwrap();
            assert!(matches!(
                next(&mut launches, &mut reports, &worker),
                Dispatch::Deferred
            ));
            assert_eq!(reports.back().unwrap().result.request, id);
            assert_eq!(
                reports.back().unwrap().result.code,
                ClipResultCode::Cancelled
            );
            assert_eq!(launches.len(), 1);
            assert!(launches[0].stopped_tracks.is_empty());
        }
        assert!(
            matches!(next(&mut launches, &mut reports, &worker), Dispatch::Ready(job) if job.id == fresh)
        );
        handle.latest = worker.clone();
        Arc::make_mut(&mut worker.activations).insert(2, (192, 0));
        let stop = handle
            .queue(&doc, LauncherCommand::StopClip("low".into()))
            .unwrap();
        assert!(
            matches!(next(&mut launches, &mut reports, &worker), Dispatch::Ready(job) if job.id == stop)
        );
    }

    #[test]
    fn a_partial_scene_cancel_invalidates_escape_but_not_the_surviving_track_stop() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 1);
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        // Track-local cancellation runs during playback. A parked launch
        // serializes transport commands until the first receipt arrives.
        state.transport = ScheduledTransport::Playing;
        state.tracks = [1, 2]
            .map(|key| blue_host::engine::ClipTrackState {
                track_key: key,
                source: ClipSource::Score,
                pending: Some(blue_host::engine::ClipPending {
                    command_id: 31,
                    source: ClipSource::Stopped,
                    crossing: None,
                }),
                phase_frames: None,
            })
            .into();
        handle.latest.results.push(LauncherResult {
            request: 19,
            native_id: Some(31),
            code: ClipResultCode::Reserved,
            message: None,
        });
        let tracks = state.tracks.clone();
        let escape = handle.queue(&doc, LauncherCommand::Cancel(19)).unwrap();
        let scoped = handle
            .queue(&doc, LauncherCommand::CancelTrack(19, 2))
            .unwrap();
        observe_run(&mut handle, 1);
        let later = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        later.transport = ScheduledTransport::Playing;
        later.tracks = tracks;
        later.tracks[0].pending = None;
        let mut reports = VecDeque::new();
        let mut launches = VecDeque::new();
        let mut next =
            || next_command(&pending, &mut launches, &mut reports, None, &handle.latest).unwrap();
        assert!(matches!(next(), Dispatch::Deferred));
        assert!(matches!(next(), Dispatch::Ready(job) if job.id == scoped));
        assert_eq!(reports.back().unwrap().result.request, escape);
    }

    #[test]
    fn synth_refresh_waits_for_every_remaining_track_after_consumption() {
        use blue_host::engine::{ClipPending, ClipTrackState};

        let (mut handle, _rx, _) = channel(&document(), LauncherCommand::Power);
        observe_run(&mut handle, 4);
        let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
        state.transport = ScheduledTransport::Playing;
        state.tracks = [1, 2]
            .into_iter()
            .map(|track_key| ClipTrackState {
                track_key,
                source: ClipSource::Clip(u64::from(track_key)),
                pending: None,
                phase_frames: None,
            })
            .collect();
        for source in [ClipSource::Clip(2), ClipSource::Score, ClipSource::Stopped] {
            state.commands_in_flight = true;
            assert!(!can_refresh_clips(state));
            state.commands_in_flight = false;
            // Track 1 was cancelled. Track 2 still owns the crossing.
            state.tracks[1].pending = Some(ClipPending {
                command_id: 8,
                source,
                crossing: None,
            });
            assert!(!can_refresh_clips(state));
            state.tracks[1].pending = None;
            assert!(can_refresh_clips(state));
        }
    }

    #[test]
    fn confirmed_transport_controls_are_serialized_and_fenced() {
        let doc = document();
        let (mut handle, rx, _) = channel(&doc, LauncherCommand::Power);
        rx.recv().unwrap();
        observe_run(&mut handle, 4);
        assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
        Arc::get_mut(handle.latest.state.as_mut().unwrap())
            .unwrap()
            .transport = ScheduledTransport::Playing;
        let id = handle.queue(&doc, LauncherCommand::Pause).unwrap();
        assert_eq!(rx.recv().unwrap().observed_run, 4);
        assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
        assert!(handle.queue(&doc, LauncherCommand::Resume).is_err());
        let mut snapshot = handle.latest.clone();
        snapshot.results.push(LauncherResult {
            request: id,
            native_id: Some(6),
            code: ClipResultCode::Applied,
            message: None,
        });
        let mut state = snapshot.state.take().unwrap();
        drop(handle.latest.state.take());
        Arc::get_mut(&mut state).unwrap().transport = ScheduledTransport::Paused;
        snapshot.state = Some(state);
        *handle.published.lock().unwrap() = snapshot;
        handle.refresh();
        assert!(handle.queue(&doc, LauncherCommand::Pause).is_err());
        assert!(handle.queue(&doc, launch()).is_err());
        assert!(
            handle
                .queue(&doc, LauncherCommand::Return(vec![1], ClipGrid::Immediate))
                .is_err()
        );
        assert!(handle.queue(&doc, LauncherCommand::Resume).is_ok());
        assert_eq!(rx.recv().unwrap().observed_run, 4);
    }

    #[test]
    fn launcher_admission_requires_a_run_and_first_rejection_is_terminal() {
        let mut report = LauncherResult {
            request: 1,
            native_id: Some(1),
            code: ClipResultCode::Ready,
            message: None,
        };
        assert_eq!(confirm_start(&report, 0, true), Ok(false));
        assert!(confirm_start(&report, 0, false).is_err());
        report.code = ClipResultCode::Applied;
        assert!(confirm_start(&report, 0, true).is_err());
        assert_eq!(confirm_start(&report, 1, true), Ok(true));
        report.code = ClipResultCode::Rejected;
        report.message = Some("Block preflight rejected the first request.".into());
        assert_eq!(
            confirm_start(&report, 0, true),
            Err(report.message.clone().unwrap())
        );
    }

    #[test]
    fn powered_fallback_requires_a_definite_capability_refusal() {
        let cancelled = AtomicBool::new(false);
        let refusal = || Err(LauncherError::Unavailable("no Clip feedback".into()));
        assert!(matches!(
            powered_admission(refusal(), &cancelled),
            Ok(Some(_))
        ));
        assert!(matches!(powered_admission(Ok(()), &cancelled), Ok(None)));
        assert!(
            powered_admission(Err(LauncherError::Failed("timeout".into())), &cancelled).is_err()
        );
        cancelled.store(true, Ordering::Release);
        assert!(powered_admission(refusal(), &cancelled).is_err());
    }

    #[test]
    fn powered_parked_owner_accepts_a_first_launch_only_after_readiness() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 0);
        assert!(handle.queue(&doc, launch()).is_err());
        assert!(handle.queue(&doc, LauncherCommand::PlayScore).is_err());
        let _worker = Performer::new(handle.latest.input.clone());
        assert!(
            handle
                .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
                .is_err()
        );
        handle.queue(&doc, LauncherCommand::PlayScore).unwrap();
        assert_eq!(pending.try_recv().unwrap().observed_run, 0);
        assert!(handle.queue(&doc, launch()).is_err());
        handle.queue(&doc, LauncherCommand::Park).unwrap();
        assert!(pending.try_recv().is_err());
        let start = handle.transport_request.unwrap();
        observe_run(&mut handle, 1);
        Arc::get_mut(handle.latest.state.as_mut().unwrap())
            .unwrap()
            .transport = ScheduledTransport::Playing;
        handle.latest.results.push(LauncherResult {
            request: start,
            native_id: Some(10),
            code: ClipResultCode::Applied,
            message: None,
        });
        *handle.published.lock().unwrap() = handle.latest.clone();
        handle.refresh();
        let stop = pending.try_recv().unwrap();
        assert!(matches!(stop.command, LauncherCommand::Park));
        assert_eq!(stop.observed_run, 1);
        handle.queue(&doc, LauncherCommand::Park).unwrap();
        assert!(pending.try_recv().is_err());
    }

    #[test]
    fn launcher_queue_checks_document_before_admitting_requests() {
        let doc = document();
        let (mut handle, pending, first) = channel(&doc, launch());
        assert_eq!(pending.try_recv().unwrap().id, first);
        assert!(handle.queue(&doc, launch()).is_err());
        assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
        observe_run(&mut handle, 0);
        assert!(handle.queue(&doc, launch()).is_err());
        assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
        observe_run(&mut handle, 1);
        let mut replaced = doc.clone();
        assert!(
            replaced
                .load_xml(FIXTURE, "replacement.blue", "launcher-worker")
                .ok
        );
        assert!(handle.queue(&replaced, launch()).is_err());
        assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
        let next = handle.queue(&doc, launch()).unwrap();
        assert!(next > first);
        let queued = pending.try_recv().unwrap();
        assert_eq!(queued.id, next);
        assert_eq!(queued.observed_run, 1);
    }

    #[test]
    fn control_edits_keep_every_kind_of_playback_running() {
        use blue_data::project::{
            ArrangementEdit, BsbEdit, BsbPresetEdit, EffectEdit, LayerEdit, LiveEdit, MixerEdit,
            MixerTap, ProjectOperation,
        };

        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Kind {
            Ordinary,
            WithoutWriter,
            Clips,
            ProjectAudio,
        }
        fn submit(
            doc: &mut ProjectDocument,
            operation: ProjectOperation,
        ) -> blue_data::project::ProjectChange {
            doc.submit(operation).unwrap().unwrap()
        }

        for kind in [
            Kind::Ordinary,
            Kind::WithoutWriter,
            Kind::Clips,
            Kind::ProjectAudio,
        ] {
            let mut doc = ProjectDocument::default();
            let fixture = include_str!("../../../../../rust/fixtures/bsb-controls.blue");
            let fixture = fixture.replacen(
                "<score",
                "<mixer><enabled>true</enabled><channel><name>Master</name>\
                 <outChannel>Master</outChannel><level>-6</level>\
                 <effectsChain bin=\"pre\"/><effectsChain bin=\"post\"/></channel>\
                 <channelList list=\"subChannels\"><channel><name>Return</name>\
                 <outChannel>Master</outChannel><level>0</level><effectsChain bin=\"pre\"/>\
                 <effectsChain bin=\"post\"><send><sendChannel>Master</sendChannel>\
                 <level>0.5</level><enabled>true</enabled></send></effectsChain>\
                 </channel></channelList></mixer><score",
                1,
            );
            assert!(doc.load_xml(&fixture, "controls.blue", "playback-kinds").ok);
            let bus = doc.mixer_snapshot().channels[0].id.clone();
            let patch = doc.mixer_patch(MixerEdit::AddEffect {
                channel: bus,
                tap: MixerTap::Pre,
                edits: vec![EffectEdit::Definition {
                    name: "Half".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.5".into(),
                    comments: String::new(),
                }],
            });
            submit(&mut doc, ProjectOperation::Mixer(patch));
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let state = plan.live_state(&doc).unwrap();
            let mut player = Player::default();
            let mut run = Run {
                schedule: None,
                audition: None,
                launcher: None,
                pause: None,
                cancelled: Arc::default(),
                current: Arc::default(),
                worker: None,
                latest: Observation::default(),
            };
            let mut performer = None;
            match kind {
                Kind::Ordinary => {
                    player.live = Some(crate::engine::live::Live::new(plan.clone(), state));
                    player.position = Some(0.5);
                }
                Kind::WithoutWriter => player.position = Some(0.5),
                Kind::Clips | Kind::ProjectAudio => {
                    let (mut handle, _, _) = channel(&doc, LauncherCommand::Power);
                    observe_run(&mut handle, 0);
                    // As the worker reports once it has looked at the project.
                    handle.compiling.store(false, Ordering::Release);
                    if kind == Kind::ProjectAudio {
                        performer = Some(Performer::new(handle.latest.input.clone()));
                        player.live = Some(crate::engine::live::Live::new_live_input(
                            plan.clone(),
                            state,
                            crate::engine::live::Queue::default(),
                        ));
                    }
                    run.launcher = Some(handle);
                }
            }
            player.server = Some(run);

            let check = |player: &mut Player,
                         doc: &ProjectDocument,
                         change: &blue_data::project::ProjectChange| {
                let edit = change.inverse.live_edit().expect("a control edit");
                assert_ne!(edit, LiveEdit::Clips);
                player.reconcile(Some((doc, edit)));
                assert!(
                    player.server.is_some() && !player.failed,
                    "{kind:?} {edit:?}"
                );
                if let Some(handle) = player.server.as_mut().unwrap().launcher.as_mut() {
                    assert_eq!(handle.latest.revision, doc.revision(), "{kind:?}");
                }
            };
            let target = doc.instrument_targets()[0].id.clone();
            let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
            for index in 0..5 {
                let operation = match index {
                    0 | 1 => {
                        let edit = if index == 0 {
                            BsbEdit::SetValue {
                                widget: "gain-control".into(),
                                value: 0.5,
                            }
                        } else {
                            BsbEdit::SetText {
                                widget: "note".into(),
                                value: "changed".into(),
                            }
                        };
                        let target = target.clone();
                        ProjectOperation::Arrangement(
                            doc.arrangement_patch(ArrangementEdit::Bsb { target, edit }),
                        )
                    }
                    2 => ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
                        target: master.clone(),
                        level: -9.,
                    })),
                    _ => ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
                        target: master.clone(),
                        muted: Some(index == 3),
                        solo: None,
                    })),
                };
                let change = submit(&mut doc, operation);
                check(&mut player, &doc, &change);
                let undo = doc.replay(&change.inverse).unwrap();
                check(&mut player, &doc, &undo);
                let redo = doc.replay(&undo.inverse).unwrap();
                check(&mut player, &doc, &redo);
            }
            if let Some(live) = &player.live {
                assert!(live.follows(&doc), "{kind:?}");
            }
            // A stored preset has nothing to hear, so it adds no notice.
            let before = player.messages().to_string();
            if let Some(live) = &player.live {
                live.queue().take_notice();
            }
            let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
                target: target.clone(),
                edit: BsbEdit::Presets {
                    edit: BsbPresetEdit::AddFolder {
                        parent: vec![],
                        name: "Stored".into(),
                    },
                },
            });
            let change = submit(&mut doc, ProjectOperation::Arrangement(patch));
            check(&mut player, &doc, &change);
            match &player.live {
                Some(live) => assert_eq!(live.queue().take_notice(), None, "{kind:?}"),
                None => assert_eq!(player.messages(), before, "{kind:?}"),
            }

            // Switches follow, each on its own with its undo and redo.
            let channels = doc.mixer_snapshot().channels;
            let bus = channels.iter().find(|c| c.name == "Return").unwrap();
            let (effect, send) = (bus.pre[0].id.clone(), bus.post[0].id.clone());
            let layer = doc.automation_snapshot().layers[0].id.clone();
            let entry = |target| MixerEdit::SetEntryEnabled {
                target,
                enabled: false,
            };
            let mixer = [
                entry(effect),
                entry(send),
                MixerEdit::SetPanningEnabled { enabled: true },
                MixerEdit::SetEnabled { enabled: false },
            ];
            for index in 0..mixer.len() + 2 {
                let operation = match index.checked_sub(mixer.len()) {
                    None => ProjectOperation::Mixer(doc.mixer_patch(mixer[index].clone())),
                    Some(0) => ProjectOperation::Arrangement(doc.arrangement_patch(
                        ArrangementEdit::SetEnabled {
                            target: target.clone(),
                            enabled: false,
                        },
                    )),
                    Some(_) => ProjectOperation::Layer(
                        doc.layer_patch(layer.clone(), LayerEdit::SetMuted { muted: true }),
                    ),
                };
                let change = submit(&mut doc, operation);
                check(&mut player, &doc, &change);
                let undo = doc.replay(&change.inverse).unwrap();
                check(&mut player, &doc, &undo);
                let redo = doc.replay(&undo.inverse).unwrap();
                check(&mut player, &doc, &redo);
            }
            if let Some(live) = &player.live {
                assert!(live.follows(&doc), "{kind:?}");
            }
            // The text field is compiled, so every kind reports a notice.
            let notice = match &player.live {
                Some(live) => live.queue().take_notice().unwrap_or_default(),
                None => player.messages().to_string(),
            };
            assert!(notice.contains("next Play"), "{kind:?} {notice}");
            drop(performer);
        }
    }

    #[test]
    fn edits_made_while_project_audio_compiled_are_heard_when_it_is_ready() {
        use blue_data::project::{MixerEdit, ProjectOperation};

        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue");
        assert!(doc.load_xml(xml, "gain.blue", "compiling").ok);
        let (handle, _, _) = channel(&doc, LauncherCommand::Power);
        let ready = handle.live_ready.clone();
        let mut player = Player::default();
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(&doc).unwrap();
        let channels = doc.mixer_snapshot().channels;
        let mut level = |player: &mut Player, index: usize, level| {
            let target = channels[index].id.clone();
            let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        };
        level(&mut player, 0, -3.);
        // Nothing was deferred, so nothing says so while it compiles.
        assert!(
            !player.messages().contains("next Play"),
            "{}",
            player.messages()
        );
        *ready.lock().unwrap() = Some(LiveReady::new_live_input(plan, state, Default::default()));
        // The next poll adopts the pass; no further edit is needed.
        player.adopt_live_input();
        let notice = player.live.as_ref().unwrap().queue().take_notice();
        assert_eq!(notice, None);
        let written: Vec<_> = player
            .take_committed_values()
            .unwrap()
            .concat()
            .into_iter()
            .map(|(_, value)| value)
            .collect();
        assert_eq!(written, [-3.]);
    }

    /// A launcher as the UI sees it while its worker compiles.
    fn starting(doc: &ProjectDocument) -> (Player, Arc<Mutex<Option<LiveReady>>>, Performer) {
        let (mut handle, _, _) = channel(doc, launch());
        observe_run(&mut handle, 0);
        let ready = handle.live_ready.clone();
        let performer = Performer::new(handle.latest.input.clone());
        let mut player = Player::default();
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        (player, ready, performer)
    }

    fn dry_shared_xml() -> String {
        let mixer = include_str!("../../../../../rust/fixtures/automation-gain.blue")
            .split_once("<mixer>")
            .unwrap()
            .1
            .split_once("</mixer>")
            .unwrap()
            .0;
        FIXTURE
            .replace("outs aTone, aTone", "blueMixerOut aTone, aTone")
            .replace(
                "</arrangement>",
                &format!(r#"</arrangement><mixer panningEnabled="false">{mixer}</mixer>"#),
            )
    }

    fn dry_shared_project() -> ProjectDocument {
        let xml = dry_shared_xml();
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "shared.blue", "shared").ok);
        doc
    }

    #[test]
    fn score_first_requires_the_original_mixer_writers_and_startup() {
        let xml = dry_shared_xml().replace(r#"<track name="First" uniqueId="first"/>"#,
            r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
            <score>i1 0 3.9 440 0.12</score></soundObject></track>"#);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "routed.blue", "routed").ok);
        let mut tailed = ProjectDocument::default();
        let with_tail = xml.replace("<extraRenderTime>0", "<extraRenderTime>4");
        assert!(tailed.load_xml(&with_tail, "tail.blue", "tail").ok);
        assert_eq!(tailed.mixer_snapshot().extra_render_time, 4.);
        for emit_metering in [true, false] {
            let ordinary = blue_host::compile_playback_observed(
                &doc,
                &Default::default(),
                blue_data::project::CsdOptions { emit_metering },
            )
            .0
            .unwrap();
            let (score, plan) = prepare_mixer_clips(&doc, emit_metering, &Arc::default()).unwrap();
            assert!(!score.events.is_empty());
            let (layout, _) = score_routing(&doc, &ordinary, &score, &plan).unwrap();
            assert!(layout.matches_shared_plan(&score, &plan));
            let (source, _) = layout
                .csd_text
                .split_once(";Blue Mixer Instrument")
                .unwrap();
            assert!(source.contains("ga_bluemix_0_0 +="));
            let refused = |other: &EnginePlan, candidate: &PreparedClipScore| {
                assert!(matches!(
                    score_routing(&doc, other, candidate, &plan),
                    Err(LauncherError::Unavailable(_))
                ));
            };
            let mut other = ordinary.clone();
            other.playback.csd_text.push_str("; changed");
            refused(&other, &score);
            let mut other = ordinary.clone();
            other.playback.parameters[0]
                .compilation_var_name
                .push_str("_changed");
            refused(&other, &score);
            let mut other = ordinary.clone();
            other
                .playback
                .mixer_gate_bindings
                .as_mut()
                .unwrap()
                .gates
                .swap(0, 1);
            refused(&other, &score);
            let mut other = ordinary.clone();
            other.render_start = 1.;
            refused(&other, &score);
            let mut other = ordinary.clone();
            other.controls[0].value = -42.;
            refused(&other, &score);
            let mut other = ordinary.clone();
            other.playback.mixer_gate_bindings.as_mut().unwrap().gates[0].initial ^= 1;
            refused(&other, &score);
            let mut other = ordinary.clone();
            other.revision += 1;
            refused(&other, &score);
            let (foreign, _) = prepare_mixer_clips(&doc, emit_metering, &Arc::default()).unwrap();
            refused(&ordinary, &foreign);

            let with_tail = blue_host::compile_playback_observed(
                &tailed,
                &Default::default(),
                blue_data::project::CsdOptions { emit_metering },
            )
            .0
            .unwrap();
            let (score, plan) =
                prepare_mixer_clips(&tailed, emit_metering, &Arc::default()).unwrap();
            assert!(matches!(
                score_routing(&tailed, &with_tail, &score, &plan),
                Err(LauncherError::Unavailable(_))
            ));
        }
    }

    #[test]
    fn score_first_keeps_render_windows_on_the_ordinary_mixer() {
        let xml = dry_shared_xml().replace(r#"<track name="First" uniqueId="first"/>"#,
            r#"<track name="First" uniqueId="first"><soundObject type="blue.soundObject.GenericScore">
            <startTime>0</startTime><subjectiveDuration>16</subjectiveDuration><timeBehavior>2</timeBehavior>
            <score>i1 0 15 440 0.12</score></soundObject></track>"#);
        for (start, end) in [(0, 4), (1, -1)] {
            let window = xml.replace("</blueData>", &format!(
                "<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>"));
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(&window, "window.blue", "window").ok);
            let ordinary = doc.to_realtime_engine_plan().unwrap();
            let (score, plan) = prepare_mixer_clips(&doc, false, &Arc::default()).unwrap();
            assert_eq!(score.start_beat, f64::from(start));
            assert_eq!(score.bounded, end > 0);
            assert!(doc.prepare_shared_mixer_routing(&score, &plan).is_ok());
            assert!(!ordinary.can_share_mixer_with_launcher(&doc, &plan));
            assert!(matches!(
                score_routing(&doc, &ordinary, &score, &plan),
                Err(LauncherError::Unavailable(_))
            ));
        }
    }

    #[test]
    fn score_first_never_reuses_project_grants_to_execute_clip_scripts() {
        let xml = dry_shared_xml()
            .replacen(
                "blue.soundObject.GenericScore",
                "blue.soundObject.JavaScriptObject",
                1,
            )
            .replacen(
                "<score>i1 0 3.9 220 0.12</score>",
                "<javaScriptCode>score = '';</javaScriptCode>",
                1,
            );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "script.blue", "script").ok);
        let error = prepare_mixer_clips(&doc, false, &Arc::default()).unwrap_err();
        assert!(error.contains("Allow scripts"), "{error}");
    }

    #[test]
    fn launcher_handoff_orders_held_mutes_before_levels() {
        use blue_data::project::{MixerEdit, ProjectOperation};
        for routed in [true, false] {
            for after_ready in [false, true] {
                for (strip, boost) in [(0, false), (0, true), (1, true)] {
                    let mut doc = dry_shared_project();
                    let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
                    let state = plan.live_state(&doc).unwrap();
                    let route =
                        routed.then(|| shared_routing(&doc, &score, &plan).unwrap().unwrap());
                    let (mut player, ready, _performer) = starting(&doc);
                    let queue = crate::engine::live::Queue::default();
                    let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
                    let hand_over = HandOver {
                        ready,
                        unheard: handle.unheard.clone(),
                    };
                    let plan = Arc::new(plan);
                    let publish = || {
                        hand_over
                            .publish(plan.clone(), state, queue.clone(), route)
                            .unwrap()
                    };
                    // Simulate the worker publishing while the UI still
                    // owns an edit, before adoption takes the second snapshot.
                    let strips = doc.mixer_snapshot().channels;
                    // An earlier layout edit must not ride the startup gate.
                    if routed && strip == 0 && boost {
                        let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
                        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                    }
                    let edits = [
                        MixerEdit::SetChannelGates {
                            target: strips[strip].id.clone(),
                            muted: Some(true),
                            solo: None,
                        },
                        MixerEdit::SetChannelLevel {
                            target: strips[1].id.clone(),
                            level: 0.,
                        },
                    ];
                    for edit in edits.into_iter().take(if boost { 2 } else { 1 }) {
                        let patch = doc.mixer_patch(edit);
                        doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
                    }
                    if after_ready {
                        publish();
                        player.advance_live_input_revision(&doc, Some(false));
                    } else {
                        player.advance_live_input_revision(&doc, Some(false));
                        publish();
                    }
                    player.adopt_live_input();
                    let mut writes = Vec::new();
                    crate::engine::live::Delivery::default()
                        .record(&plan, &queue, &mut writes)
                        .unwrap();
                    assert_eq!(writes.len(), if boost { 2 } else { 1 }, "{writes:?}");
                    if routed {
                        assert_eq!(writes[0], "switch barrier");
                    } else {
                        assert!(
                            writes[0].starts_with("gates=") && writes[0].contains('0'),
                            "{writes:?}"
                        );
                    }
                    if boost {
                        assert_eq!(writes[1], "study-gain=0");
                    }
                }
            }
        }
    }

    #[test]
    fn shared_insert_refusal_retries_only_a_definitively_declined_compiler_layout() {
        let doc = dry_shared_project();
        let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
        let plain = shared_routing(&doc, &score, &plan).unwrap().unwrap();
        let inserts = shared_inserts(&doc, &score, &plan).unwrap().unwrap();
        let cancelled = AtomicBool::new(false);
        for (refusal, stopped, expected) in [
            (None, false, vec![true]),
            (
                Some(EngineError::UnsupportedCapability(
                    EngineError::SHARED_MIXER_COMPILE_REFUSAL,
                )),
                false,
                vec![true, false],
            ),
            (
                Some(EngineError::UnsupportedCapability(
                    EngineError::SHARED_MIXER_COMPILE_REFUSAL,
                )),
                true,
                vec![true],
            ),
            (Some(EngineError::Timeout("routing")), false, vec![true]),
            (
                Some(EngineError::UnsupportedCapability("missing live routing")),
                false,
                vec![true],
            ),
        ] {
            let mut attempts = Vec::new();
            let success = refusal.is_none() || expected.len() == 2;
            let mut refusal = refusal;
            let (selected, result) =
                admit_shared_layout(&plain, Some(&inserts), &cancelled, |layout| {
                    attempts.push(layout.dynamic_owners().unwrap().supports_cold_placements());
                    cancelled.store(stopped, Ordering::Release);
                    refusal.take().map_or(Ok(()), Err)
                });
            assert_eq!(attempts, expected);
            assert_eq!(result.is_ok(), success);
            let chosen = if expected.len() == 2 {
                &plain
            } else {
                &inserts
            };
            assert!(Arc::ptr_eq(&selected.0, &chosen.0));
            assert!(Arc::ptr_eq(&selected.1, &chosen.1));
        }
    }

    #[test]
    fn launcher_queues_a_stereo_trim_only_on_the_confirmed_insert_layout() {
        use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectOperation};

        for cold in [true, false] {
            let mut doc = dry_shared_project();
            let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            let state = plan.live_state(&doc).unwrap();
            let routing = if cold {
                shared_inserts(&doc, &score, &plan)
            } else {
                shared_routing(&doc, &score, &plan)
            }
            .unwrap()
            .unwrap();
            let (mut player, ready, _performer) = starting(&doc);
            let queue = crate::engine::live::Queue::default();
            let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
            HandOver {
                ready,
                unheard: handle.unheard.clone(),
            }
            .publish(Arc::new(plan), state, queue.clone(), Some(routing))
            .unwrap();
            player.adopt_live_input();
            assert!(!queue.has_pending());
            let patch = doc.mixer_patch(MixerEdit::AddEffect {
                channel: doc.mixer_snapshot().channels[0].id.clone(),
                tap: MixerTap::Post,
                edits: vec![EffectEdit::Definition {
                    name: "Stereo trim".into(),
                    inputs: 2,
                    outputs: 2,
                    modern: true,
                    code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                    comments: String::new(),
                }],
            });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            assert_eq!(queue.has_pending(), cold);
            assert!(player.clips_active() && !player.failed);
        }
    }

    #[test]
    fn launcher_handoff_never_installs_a_deferred_layout_with_a_fader() {
        use blue_data::project::{EffectEdit, MixerEdit, MixerTap, ProjectOperation};

        for cold in [true, false] {
            for after_ready in [false, true] {
                let mut doc = dry_shared_project();
                let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
                let state = plan.live_state(&doc).unwrap();
                let route = if cold {
                    shared_inserts(&doc, &score, &plan)
                } else {
                    shared_routing(&doc, &score, &plan)
                }
                .unwrap()
                .unwrap();
                let plan = Arc::new(plan);
                let (mut player, ready, _performer) = starting(&doc);
                let queue = crate::engine::live::Queue::default();
                let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
                let hand_over = HandOver {
                    ready,
                    unheard: handle.unheard.clone(),
                };
                let publish = || {
                    hand_over
                        .publish(plan.clone(), state, queue.clone(), Some(route))
                        .unwrap()
                };
                let [source, master] = doc.mixer_snapshot().channels.try_into().unwrap();
                let layout = if cold {
                    MixerEdit::AddEffect {
                        channel: source.id.clone(),
                        tap: MixerTap::Post,
                        edits: vec![EffectEdit::Definition {
                            name: "Trim".into(),
                            inputs: 2,
                            outputs: 2,
                            modern: true,
                            code: "aout1 = ain1 * 0.5\naout2 = ain2 * 0.25".into(),
                            comments: String::new(),
                        }],
                    }
                } else {
                    MixerEdit::AddSubchannel {}
                };
                let edit = |doc: &mut ProjectDocument, edit| {
                    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
                        .unwrap()
                        .unwrap()
                };
                let change = edit(&mut doc, layout);
                if after_ready {
                    publish();
                    player.advance_live_input_revision(&doc, Some(true));
                } else {
                    player.advance_live_input_revision(&doc, Some(true));
                    publish();
                }
                player.adopt_live_input();
                assert!(!queue.has_pending());
                let fader = edit(
                    &mut doc,
                    MixerEdit::SetChannelLevel {
                        target: master.id,
                        level: 0.,
                    },
                );
                player.reconcile(Some((&doc, fader.inverse.live_edit().unwrap())));
                let mut writes = Vec::new();
                crate::engine::live::Delivery::default()
                    .record(&plan, &queue, &mut writes)
                    .unwrap();
                assert_eq!(writes, ["study-gain=0"]);
                let mute = edit(
                    &mut doc,
                    MixerEdit::SetChannelGates {
                        target: source.id,
                        muted: Some(true),
                        solo: None,
                    },
                );
                player.reconcile(Some((&doc, mute.inverse.live_edit().unwrap())));
                writes.clear();
                crate::engine::live::Delivery::default()
                    .record(&plan, &queue, &mut writes)
                    .unwrap();
                assert_eq!(writes, ["switch barrier"]);
                for action in [mute, fader] {
                    let undo = doc.replay(&action.inverse).unwrap();
                    player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
                }
                crate::engine::live::Delivery::default()
                    .record(&plan, &queue, &mut writes)
                    .unwrap();
                let undo = doc.replay(&change.inverse).unwrap();
                player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
                assert!(player.take_single_route());
                let redo = doc.replay(&undo.inverse).unwrap();
                player.reconcile(Some((&doc, redo.inverse.live_edit().unwrap())));
                assert!(player.take_single_route() && player.clips_active() && !player.failed);
            }
        }
    }

    #[test]
    fn launcher_hands_over_only_confirmed_shared_routes() {
        use blue_data::project::{MixerEdit, ProjectOperation};

        for admitted in [true, false] {
            let mut doc = dry_shared_project();
            let (score, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            let state = plan.live_state(&doc).unwrap();
            let routing = shared_routing(&doc, &score, &plan).unwrap().unwrap();
            assert!(routing.0.is_dynamic());
            let (mut player, ready, _performer) = starting(&doc);
            let queue = crate::engine::live::Queue::default();
            let handle = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
            let hand_over = HandOver {
                ready: ready.clone(),
                unheard: handle.unheard.clone(),
            };
            assert!(ready.lock().unwrap().is_none());
            hand_over
                .publish(
                    Arc::new(plan),
                    state,
                    queue.clone(),
                    admitted.then_some(routing),
                )
                .unwrap();
            player.adopt_live_input();
            assert_eq!(player.live.as_ref().unwrap().routed.is_some(), admitted);
            let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            assert_eq!(queue.has_pending(), admitted);
            assert!(player.clips_active() && !player.failed);
        }
    }

    #[test]
    fn clip_controls_are_heard_before_and_after_the_graph_is_published() {
        use blue_data::project::{MixerEdit, ProjectOperation};

        let mut doc = ProjectDocument::default();
        let xml = FIXTURE.replace(
            "<clips ",
            "<mixer><enabled>true</enabled><channel><name>Master</name>\
             <outChannel>Master</outChannel><level>-6</level></channel></mixer><clips ",
        );
        assert!(doc.load_xml(&xml, "gain.blue", "clip-controls").ok);
        fn level(
            doc: &mut ProjectDocument,
            player: &mut Player,
            level: f64,
        ) -> blue_data::project::ProjectChange {
            let target = doc.mixer_snapshot().channels.last().unwrap().id.clone();
            let patch = doc.mixer_patch(MixerEdit::SetChannelLevel { target, level });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((doc, change.inverse.live_edit().unwrap())));
            change
        }
        let written = |player: &mut Player| -> Vec<f64> {
            player
                .take_committed_values()
                .into_iter()
                .flatten()
                .flatten()
                .map(|(_, value)| value)
                .collect()
        };
        let publish = |doc: &ProjectDocument, ready: &Mutex<Option<LiveReady>>| {
            let (_, plan) = doc.prepare_clips(false, Default::default()).unwrap();
            let state = plan.live_state(doc).unwrap();
            let queue = crate::engine::live::Queue::default();
            let values: Vec<_> = plan.controls.iter().map(|c| c.value).collect();
            *ready.lock().unwrap() = Some(LiveReady::new_live_input(Arc::new(plan), state, queue));
            values
        };
        let (mut player, ready, _performer) = starting(&doc);
        // The worker compiled the revision before these edits.
        let compiled = doc.clone();
        level(&mut doc, &mut player, -3.);
        assert!(player.live.is_none() && !player.messages().contains("next Play"));
        // The worker hands over with the edit already queued, ahead of the
        // first note it goes on to ask for.
        let (_, plan) = compiled.prepare_clips(false, Default::default()).unwrap();
        let state = plan.live_state(&compiled).unwrap();
        let queue = crate::engine::live::Queue::default();
        let unheard = player.server.as_ref().unwrap().launcher.as_ref().unwrap();
        HandOver {
            ready: ready.clone(),
            unheard: unheard.unheard.clone(),
        }
        .publish(Arc::new(plan), state, queue.clone(), None)
        .unwrap();
        assert!(queue.has_pending());
        player.adopt_live_input();
        assert_eq!(written(&mut player), [-3.]);

        let change = level(&mut doc, &mut player, -9.);
        assert_eq!(written(&mut player), [-9.]);
        let undo = doc.replay(&change.inverse).unwrap();
        player.reconcile(Some((&doc, undo.inverse.live_edit().unwrap())));
        assert_eq!(written(&mut player), [-3.]);
        assert!(!player.messages().contains("next Play"));
        assert!(player.clips_active() && !player.failed);

        // A second launch starts from the edited project with nothing queued.
        let (mut player, ready, _performer) = starting(&doc);
        assert!(publish(&doc, &ready).contains(&-3.));
        player.adopt_live_input();
        assert!(written(&mut player).is_empty());
    }

    #[test]
    fn keys_follow_every_instrument_of_a_prepared_clips_graph() {
        use crate::engine::input::{
            MidiTarget,
            routing::{FocusedTarget, Mode, Routing},
        };

        let second = |id: u32, body: &str| {
            format!(
                "<instrumentAssignment arrangementId=\"{id}\" isEnabled=\"true\">\
                 <instrument type=\"blue.orchestra.GenericInstrument\">\
                 <instrumentText>{body}</instrumentText></instrument></instrumentAssignment>"
            )
        };
        let xml = FIXTURE.replace(
            "</arrangement>",
            &format!(
                "{}{}</arrangement>",
                second(2, "outs p5, p5"),
                second(3, "")
            ),
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "keys.blue", "clip-keys").ok);
        let (score, _) = doc.prepare_clips(false, Default::default()).unwrap();
        let port = crate::engine::input::Port::default();
        let _performer = performer(port.clone(), &score);
        let routing = Routing::default();
        let resolve = |index: usize| {
            let target = doc.instrument_targets()[index].id.clone();
            routing.focus(FocusedTarget::Orchestra(
                doc.assignment_key(&target).unwrap(),
            ));
            routing.resolve_active(&doc, &port, 1)
        };
        assert_eq!(resolve(1), Ok(MidiTarget::Number(2)));
        // An instrument without code is not in the graph.
        assert!(resolve(2).is_err());
        routing.set_mode(Mode::Direct);
        assert_eq!(
            routing.resolve_active(&doc, &port, 2),
            Ok(MidiTarget::Number(2))
        );
        assert!(routing.resolve_active(&doc, &port, 3).is_err());
    }

    #[test]
    fn script_clips_start_only_with_their_grant_and_stop_when_cancelled() {
        let script = |code: &str| {
            let xml = FIXTURE
                .replacen(
                    "blue.soundObject.GenericScore",
                    "blue.soundObject.JavaScriptObject",
                    1,
                )
                .replacen(
                    "<score>i1 0 3.9 220 0.12</score>",
                    &format!("<javaScriptCode>{code}</javaScriptCode>"),
                    1,
                );
            let mut doc = ProjectDocument::default();
            assert!(doc.load_xml(&xml, "script.blue", "clip-script").ok);
            doc
        };
        let start = |doc: ProjectDocument, javascript| {
            let startup = Startup {
                for_play: false,
                runtime: Runtime::default(),
                document: doc,
                directory: None,
                host: blue_host::Options {
                    javascript,
                    ..Default::default()
                },
                ordinary: None,
                metering: false,
                log: Log::default(),
                capture_path: None,
            };
            startup.start(launch(), Arc::default()).unwrap().0
        };
        // Refused while preparing, so no engine is ever opened.
        let mut run = start(script("score = 'i1 0 1 220 0.1';"), false);
        let error = run.worker.take().unwrap().join().unwrap().unwrap_err();
        assert!(error.contains("Allow scripts"), "{error}");

        let mut run = start(script("while (true) {}"), true);
        thread::sleep(Duration::from_millis(50));
        run.cancelled.store(true, Ordering::Release);
        let worker = run.worker.take().unwrap();
        let began = std::time::Instant::now();
        worker.join().unwrap().unwrap();
        assert!(began.elapsed() < Duration::from_secs(5));
        assert!(
            run.launcher
                .take()
                .unwrap()
                .live_ready
                .lock()
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn what_project_audio_cannot_take_is_reported_once_it_is_known() {
        use blue_data::project::{MixerEdit, ProjectOperation};

        // Whether the compile ends in a live pass, or finds none to make.
        for live_pass in [true, false] {
            let mut doc = ProjectDocument::default();
            let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue");
            assert!(doc.load_xml(xml, "gain.blue", "compiling").ok);
            let (handle, _, _) = channel(&doc, LauncherCommand::Power);
            let ready = handle.live_ready.clone();
            let compiling = handle.compiling.clone();
            let mut player = Player::default();
            player.server = Some(Run {
                schedule: None,
                audition: None,
                launcher: Some(handle),
                pause: None,
                cancelled: Arc::default(),
                current: Arc::default(),
                worker: None,
                latest: Observation::default(),
            });
            let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
            let state = plan.live_state(&doc).unwrap();
            // Compiled into the running code, so it cannot be written.
            let patch = doc.mixer_patch(MixerEdit::SetExtraRenderTime { beats: 2. });
            let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
            assert!(
                !player.messages().contains("next Play"),
                "{}",
                player.messages()
            );
            if live_pass {
                *ready.lock().unwrap() =
                    Some(LiveReady::new_live_input(plan, state, Default::default()));
                player.adopt_live_input();
                let notice = player.live.as_ref().unwrap().queue().take_notice();
                assert!(notice.is_some_and(|notice| notice.contains("next Play")));
            } else {
                compiling.store(false, Ordering::Release);
                player.adopt_live_input();
                assert!(
                    player.messages().contains("next Play"),
                    "{}",
                    player.messages()
                );
            }
        }
    }

    #[test]
    fn an_edit_leaves_a_preparation_to_finish() {
        let mut doc = document();
        let mut player = Player::default();
        let token = player.prepare();
        let target = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let patch =
            doc.mixer_patch(blue_data::project::MixerEdit::SetChannelLevel { target, level: -9. });
        let change = doc
            .submit(blue_data::project::ProjectOperation::Mixer(patch))
            .unwrap()
            .unwrap();
        player.reconcile(Some((&doc, change.inverse.live_edit().unwrap())));
        assert!(!token.load(Ordering::Acquire) && player.preparing());
    }

    #[test]
    fn meters_stay_matched_to_a_powered_session_across_input_edits_only() {
        use blue_data::project::{MidiInputEdit, MidiKeyMapping, MixerEdit, ProjectOperation};

        fn powered(doc: &ProjectDocument) -> (Player, Performer) {
            let (mut handle, _, _) = channel(doc, LauncherCommand::Power);
            observe_run(&mut handle, 0);
            let performer = Performer::new(handle.latest.input.clone());
            let mut player = Player::default();
            player.server = Some(Run {
                schedule: None,
                audition: None,
                launcher: Some(handle),
                pause: None,
                cancelled: Arc::default(),
                current: Arc::default(),
                worker: None,
                latest: Observation::default(),
            });
            (player, performer)
        }
        fn layout(document: &str, revision: u32) -> MeterLayout {
            let strip = crate::engine::MeterStrip {
                csd_key: "0".into(),
                strip_id: "master".into(),
            };
            MeterLayout::new(document.into(), revision, 2, vec![strip]).unwrap()
        }
        fn input_edit(doc: &mut ProjectDocument) -> blue_data::project::LiveEdit {
            let patch = doc.midi_input_patch(MidiInputEdit {
                key_mapping: Some(MidiKeyMapping::Midi),
                ..Default::default()
            });
            let change = doc
                .submit(ProjectOperation::MidiInput(patch))
                .unwrap()
                .unwrap();
            change.inverse.live_edit().unwrap()
        }

        let mut doc = document();
        let id = doc.document_id().to_owned();
        let started = doc.revision();
        let (mut player, _performer) = powered(&doc);
        assert!(player.meter_matches(&layout(&id, started), &id, started));

        let kind = input_edit(&mut doc);
        assert_eq!(kind, blue_data::project::LiveEdit::ManagedInput);
        // The session has not accepted the edit yet.
        assert!(!player.meter_matches(&layout(&id, started), &id, doc.revision()));
        player.reconcile(Some((&doc, kind)));
        let current = doc.revision();
        assert!(player.meter_matches(&layout(&id, started), &id, current));
        assert!(!player.meter_matches(&layout("other", started), "other", current));
        assert!(!player.meter_matches(&layout(&id, started + 9), &id, current));
        assert!(!player.meter_matches(&layout(&id, started), &id, current + 1));

        // An ordinary fallback keeps no claim from the launcher it replaced.
        let handle = player.server.as_mut().unwrap().launcher.as_mut().unwrap();
        handle.latest.ordinary = true;
        assert!(!player.meter_matches(&layout(&id, started), &id, current));
        player
            .server
            .as_mut()
            .unwrap()
            .launcher
            .as_mut()
            .unwrap()
            .latest
            .ordinary = false;

        // A layout edit waits for the next Play. The session stays powered and
        // keeps the meters it started with.
        let patch = doc.mixer_patch(MixerEdit::AddSubchannel {});
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        let kind = change.inverse.live_edit().unwrap();
        assert_eq!(kind, blue_data::project::LiveEdit::MixerStructure);
        player.reconcile(Some((&doc, kind)));
        assert!(player.server.as_ref().unwrap().launcher.is_some());
        assert!(player.meter_matches(&layout(&id, started), &id, doc.revision()));

        let (mut player, _performer) = powered(&doc);
        let started = doc.revision();
        let patch = doc.midi_input_patch(MidiInputEdit {
            key_mapping: Some(MidiKeyMapping::TuningCps),
            ..Default::default()
        });
        let change = doc
            .submit(ProjectOperation::MidiInput(patch))
            .unwrap()
            .unwrap();
        let kind = change.inverse.live_edit().unwrap();
        player.reconcile(Some((&doc, kind)));
        assert!(player.meter_matches(&layout(&id, started), &id, doc.revision()));
        player.stop();
        assert!(!player.meter_matches(&layout(&id, started), &id, doc.revision()));
    }

    #[test]
    fn powered_project_audio_with_a_metered_mixer_configures_only_shared_meters() {
        let xml = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue")
            .replace(
                "<enabled>true</enabled><extraRenderTime>",
                "<enabled>true</enabled><enableMeters>true</enableMeters><extraRenderTime>",
            );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "mix.blue", "powered-meters").ok);
        let startup = Startup {
            for_play: false,
            host: Default::default(),
            runtime: Runtime::default(),
            metering: crate::project::metering_requested(&doc),
            document: doc,
            directory: None,
            ordinary: None,
            log: Log::default(),
            capture_path: None,
        };
        assert!(startup.metering);
        let score = startup
            .document
            .prepare_scheduled_score_with(startup.metering)
            .unwrap();
        let pass = startup
            .shared_pass(score.startup.meter_binding_map.as_ref(), 1)
            .unwrap();
        let endpoint = Endpoint {
            startup: None,
            engine: "blue-engine".into(),
            zmq: "libzmq".into(),
            csound_library: None,
            realtime_output: Default::default(),
        };
        let config = startup.session_config(&endpoint, Arc::default(), Some(&pass));
        assert_eq!(config.shared_meters.as_deref(), Some(pass.manifest()));
        assert!(config.project.unwrap().meter_manifest.is_none());
    }

    #[test]
    fn launcher_replay_rejects_callbacks_captured_on_the_same_document_revision() {
        let doc = document();
        let (old, _, old_request) = channel(&doc, launch());
        let (mut new, pending, new_request) = channel(&doc, launch());
        observe_run(&mut new, 1);
        assert_ne!(old_request, new_request);
        assert_eq!(pending.try_recv().unwrap().id, new_request);
        let mut player = Player::default();
        let current_owner = new.latest.run;
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(new),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        assert!(
            player
                .command_clips_for(&doc, old.latest.run, launch())
                .is_err()
        );
        assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
        let current = player
            .command_clips_for(&doc, current_owner, launch())
            .unwrap();
        assert_eq!(pending.try_recv().unwrap().id, current);
        player.enable_preview_test(&doc);
        let error = player.live.as_ref().unwrap().queue().fail();
        assert_eq!(
            player.command_clips_for(&doc, current_owner, launch()),
            Err(error)
        );
        assert!(matches!(pending.try_recv(), Err(TryRecvError::Empty)));
    }

    #[test]
    fn pending_score_and_clip_starts_block_audition_yield_until_rejected() {
        let doc = document();
        for command in [LauncherCommand::PlayScore, launch()] {
            let mut player = Player::default();
            let (_jobs, published) =
                player.install_test_clips_launcher(&doc, false, false, 48_000., 64, vec![1]);
            let fence = player.audition_yield_fence().unwrap();
            let id = player.command_clips_for(&doc, fence.0, command).unwrap();
            assert!(player.transport_pending());
            assert!(player.audition_yield_fence().is_none());
            assert!(player.request_audition_yield(fence).is_err());
            assert!(!player.audition_handoff_active());

            published
                .lock()
                .unwrap()
                .results
                .push(Report::failed(id, "refused".into()).result);
            player.poll_test_server();
            assert_eq!(player.audition_yield_fence(), Some(fence));
        }
    }

    #[test]
    fn audition_yield_keeps_input_and_transport_fenced_and_stop_revokes_the_reply() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 0);
        let performer = Performer::new(handle.latest.input.clone());
        {
            let state = Arc::get_mut(handle.latest.state.as_mut().unwrap()).unwrap();
            state.score_participating = true;
        }
        assert!(handle.latest.audition_fence().is_none());
        Arc::get_mut(handle.latest.state.as_mut().unwrap())
            .unwrap()
            .score_participating = false;
        let port = handle.latest.input.lease().unwrap();
        let press = port.press(1, 440., 0.1).unwrap();
        assert!(!performer.suspend_if_idle());
        assert!(port.ready());
        drop(press);

        let mut player = Player::default();
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let fence = player.audition_yield_fence().unwrap();
        let (token, response) = player.request_audition_yield(fence).unwrap();
        assert!(player.command_clips_for(&doc, fence.0, launch()).is_err());
        let LauncherCommand::YieldAudition { reply, .. } = pending.try_recv().unwrap().command
        else {
            panic!("expected the handoff before any competing transport");
        };
        player.stop();
        assert!(token.load(Ordering::Acquire));
        reply.try_send(true).unwrap();
        assert!(response.try_recv().unwrap());
        assert!(!player.finish_audition_yield(&token, true));
        assert!(!player.take_audition_restore(&token));
        assert!(!player.active());
    }

    #[test]
    fn an_accepted_audition_yield_forgets_an_ended_score() {
        let doc = document();
        let (mut handle, pending, _) = channel(&doc, LauncherCommand::Power);
        pending.try_recv().unwrap();
        observe_run(&mut handle, 0);
        let _performer = Performer::new(handle.latest.input.clone());
        let mut player = Player::default();
        // A pass that ended by itself keeps its token.
        player.score = Some(crate::engine::ScorePass {
            startup: None,
            token: Arc::default(),
            gate: None,
            edited: false,
            heard: None,
            repaired: false,
            notice: None,
        });
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let fence = player.audition_yield_fence().unwrap();
        let (token, _response) = player.request_audition_yield(fence).unwrap();
        assert!(player.finish_audition_yield(&token, true));
        assert!(player.score_token().is_none());
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn launcher_worker_publishes_adoption_then_reaps_on_cancel() {
        verify_launch(false);
        verify_launch(true);
    }

    fn verify_launch(powered: bool) {
        let doc = document();
        let score = doc.prepare_clip_score().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("launcher.pcm");
        let (mut handle, pending, mut first) = channel(
            &doc,
            if powered {
                LauncherCommand::Power
            } else {
                launch()
            },
        );
        let token = Arc::<AtomicBool>::default();
        let cancelled = token.clone();
        let config = Endpoint::open(&Runtime::default(), &token, true)
            .unwrap()
            .configure(token.clone(), None, None);
        let config = capture_config(config, Some(path.clone()));
        let published = handle.published.clone();
        let run = handle.latest.run;
        let worker = spawn_worker("test-clip-launcher", Arc::default(), move || {
            perform(
                (score, None, None, None, None),
                config,
                (run, false),
                &pending,
                &published,
                &cancelled,
                &Log::default(),
                None,
            )
            .map_err(LauncherError::message)
        })
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut waiting = powered;
        let result = loop {
            handle.refresh();
            if waiting && handle.latest.state.is_some() && handle.latest.input.ready() {
                first = handle.queue(&doc, launch()).unwrap();
                waiting = false;
            }
            if handle.latest.state.as_ref().is_some_and(|state| {
                state
                    .tracks
                    .iter()
                    .any(|track| matches!(track.source, ClipSource::Clip(_)))
            }) && handle
                .latest
                .results
                .iter()
                .any(|result| result.request == first && result.code == ClipResultCode::Applied)
            {
                break true;
            }
            if worker.is_finished() || std::time::Instant::now() >= deadline {
                break false;
            }
            thread::sleep(Duration::from_millis(10));
        };
        thread::sleep(Duration::from_millis(100));
        token.store(true, Ordering::Release);
        worker.thread().unpark();
        worker.join().unwrap().unwrap();
        assert!(result, "{:?}", handle.latest);
        let captured = std::fs::read(path).unwrap();
        assert_eq!(&captured[..8], b"BLUEMAST");
        assert!(
            captured[16..]
                .as_chunks::<8>()
                .0
                .iter()
                .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
        );
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound; paced null backend"]
    fn project_audio_starts_without_the_broken_code_of_an_effect_that_is_off() {
        // A global statement refuses the Score join, so Power compiles the
        // input orchestra, whose Score startup holds the effect's code too.
        let effect = |name: &str, code: &str, on: bool| {
            format!(
                "<effectsChain bin=\"post\"><effect><name>{name}</name><enabled>{on}</enabled>\
                 <numIns>2</numIns><numOuts>2</numOuts><code>{code}</code></effect></effectsChain>"
            )
        };
        let off = effect("Off", "aout1 = nosuchopcode(ain1)\naout2 = ain2", false);
        let on = effect("On", "aout1 = otherbroken(ain1)\naout2 = ain2", true);
        for (effects, starts) in [(off.clone(), true), (off + &on, false)] {
            let chain = effects.replace("</effectsChain><effectsChain bin=\"post\">", "");
            let xml = include_str!("../../../../../rust/fixtures/sine.blue").replace(
                "<arrangement>",
                "<globalOrcSco><globalOrc>gkHeld init 1</globalOrc></globalOrcSco><arrangement>",
            );
            let xml = xml.replace(
                "</blueData>",
                &format!(
                    "<mixer><enabled>true</enabled><channel><name>Master</name>\
                     <outChannel>Master</outChannel>{chain}</channel></mixer></blueData>"
                ),
            );
            let mut doc = ProjectDocument::default();
            let loaded = doc.load_xml(&xml, "off.blue", "project-audio-retry");
            assert!(loaded.ok, "{loaded:?}");
            let directory = tempfile::tempdir().unwrap();
            let log = Log::default();
            let startup = Startup {
                for_play: false,
                host: Default::default(),
                runtime: Runtime::default(),
                document: doc,
                directory: Some(directory.path().into()),
                ordinary: None,
                metering: false,
                log: log.clone(),
                capture_path: Some(directory.path().join("audio.pcm")),
            };
            let (mut run, _) = startup
                .start(LauncherCommand::Power, Arc::default())
                .unwrap();
            let worker = run.worker.take().unwrap();
            let handle = run.launcher.take().unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            let mut ready = None;
            while ready.is_none() && !worker.is_finished() {
                assert!(std::time::Instant::now() < deadline);
                thread::sleep(Duration::from_millis(10));
                ready = handle.live_ready.lock().unwrap().take();
            }
            let messages = log.lock().unwrap().snapshot().unwrap_or_default();
            assert!(messages.contains("Powering input only"), "{messages}");
            run.cancelled.store(true, Ordering::Release);
            worker.thread().unpark();
            let result = worker.join().unwrap();
            if starts {
                let plan = ready.expect("a live pass").plan;
                assert!(!plan.playback.csd_text.contains("nosuchopcode"));
                result.unwrap();
            } else {
                // The report names what is wrong, not the effect that is off.
                let error = result.unwrap_err();
                assert!(error.contains("otherbroken"), "{error}");
                assert!(!error.contains("nosuchopcode"), "{error}");
            }
        }
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound; paced null backend"]
    fn launcher_score_refusal_reuses_the_ordinary_worker() {
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(
            include_str!("../../../../../rust/fixtures/sine.blue"),
            "score.blue",
            "score-worker-fallback",
        );
        assert!(loaded.ok, "{loaded:?}");
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ordinary.pcm");
        let log = Log::default();
        let request = Request {
            runtime: Runtime::default(),
            shared: None,
            mixer: None,
            shared_writer: false,
            queue: Default::default(),
            plan,
            directory: Some(directory.path().into()),
            looping: false,
            meters: None,
            log: log.clone(),
            capture_path: Some(path.clone()),
        };
        let startup = Startup {
            for_play: false,
            host: Default::default(),
            runtime: Runtime::default(),
            document: doc,
            directory: Some(directory.path().into()),
            ordinary: Some(request),
            metering: false,
            log: log.clone(),
            capture_path: Some(path.clone()),
        };
        let (mut run, _) = startup
            .start(LauncherCommand::PlayScore, Arc::default())
            .unwrap();
        let worker = run.worker.take().unwrap();
        worker.join().unwrap().unwrap();
        let mut handle = run.launcher.take().unwrap();
        handle.refresh();
        assert!(handle.latest.ordinary);
        assert!(handle.latest.state.is_none());
        let messages = log.lock().unwrap().snapshot().unwrap_or_default();
        assert!(
            messages.contains("Playing the prepared Score"),
            "{messages}"
        );
        let pcm = std::fs::read(path).unwrap();
        assert_eq!(&pcm[..8], b"BLUEMAST");
        assert!(
            pcm[16..]
                .as_chunks::<8>()
                .0
                .iter()
                .any(|sample| f64::from_le_bytes(*sample).abs() > 0.1)
        );
    }

    fn meter_state(transport: ScheduledTransport, run_token: u64) -> ClipSessionState {
        ClipSessionState {
            frame: 0,
            run_token,
            beat: 0.,
            pass: 0,
            applied_revision: 1,
            applied_wire_revision: 2,
            limits: blue_host::engine::ClipLimits::default(),
            retained_clips: vec![],
            commands_in_flight: false,
            sample_rate: 48_000.,
            ksmps: 64,
            transport,
            score_participating: transport == ScheduledTransport::Playing,
            audition_active: false,
            loop_range: None,
            tracks: vec![],
            results: vec![],
            effects: vec![],
            output: vec![],
            meters: None,
            meters_unavailable: false,
        }
    }

    #[test]
    fn shared_return_peaks_follow_only_the_confirmed_incarnation_and_stint() {
        use blue_host::engine::{DynamicMeterBinding, DynamicMeters, MeterWindow};
        let layout = MeterLayout::new(
            "doc".into(),
            1,
            2,
            vec![crate::engine::MeterStrip {
                csd_key: "sub_Master".into(),
                strip_id: "master".into(),
            }],
        )
        .unwrap();
        let mut pass = Pass::new(MeterPass::new(layout, 7), Arc::default());
        let log = Log::default();
        let mut state = meter_state(ScheduledTransport::Parked, 1);
        let measured = |sequence, peak| MeterWindow {
            sequence,
            lanes: vec![[peak; 3], [peak / 2.; 3]],
        };
        let room = |incarnation, window| DynamicMeters {
            bindings: Arc::from([DynamicMeterBinding {
                owner: "room".into(),
                token: 2,
                incarnation,
            }]),
            window,
            unavailable: false,
        };
        state.meters = Some(measured(1, 0.5));
        pass.deliver(&state, Some(&room(7, Some(measured(1, 0.9)))), true, &log);
        let crate::engine::MeterObservation::Data(first) = pass.current.consume() else {
            panic!("missing shared window")
        };
        assert_eq!(first.lanes.len(), 4);
        assert_eq!(first.lanes[3].max_peak, 0.45);
        assert_eq!(
            pass.current.clear_peaks(first.pass, "room", "route_2_7"),
            Some(1)
        );
        state.meters = None;
        let empty = DynamicMeters {
            bindings: Arc::default(),
            window: None,
            unavailable: false,
        };
        pass.deliver(&state, Some(&empty), true, &log);
        pass.deliver(&state, Some(&room(8, None)), true, &log);
        assert!(pass.current.return_key("room").is_none());
        state.meters = Some(measured(2, 0.4));
        pass.deliver(&state, Some(&room(8, Some(measured(2, 0.12)))), true, &log);
        assert!(
            pass.current
                .clear_peaks(first.pass, "room", "route_2_7")
                .is_none()
        );
        let crate::engine::MeterObservation::Data(next) = pass.current.consume() else {
            panic!("missing restored window")
        };
        assert_eq!(next.lanes[2].max_peak, 0.12);
        assert_eq!(next.lanes[0].peak, 0.4);
        state.run_token += 1;
        pass.deliver(&state, Some(&room(8, Some(measured(3, 0.9)))), true, &log);
        assert!(pass.current.return_key("room").is_none());
        assert!(
            pass.current
                .clear_peaks(first.pass, "room", "route_2_8")
                .is_none()
        );
    }

    #[test]
    fn pass_rotates_on_replay_and_clears_to_idle_on_park_completion_and_drop() {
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
        let observation = Arc::new(Mutex::new(Observation::default()));
        let mut pass = Pass::new(MeterPass::new(layout, 7), observation.clone());
        let state = meter_state;
        let window = |seq| blue_host::engine::MeterWindow {
            sequence: seq,
            lanes: vec![[0.2, 0.4, 0.4], [0.2, 0.4, 0.4]],
        };

        // First active stint binds pass 1 and publishes readings.
        let first = pass
            .observe(&state(ScheduledTransport::Playing, 1), false)
            .unwrap();
        first.publish(&window(1)).unwrap();
        let first_id = match first.consume() {
            crate::engine::MeterObservation::Data(frame) => frame.pass,
            other => panic!("expected data frame, got {other:?}"),
        };
        assert_eq!(first_id.pass, 1);

        // Stop/Park on an unpowered silent session invalidates and clears to Idle.
        assert!(
            pass.observe(&state(ScheduledTransport::Parked, 1), false)
                .is_none()
        );
        assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));
        assert!(matches!(
            first.consume(),
            crate::engine::MeterObservation::Unavailable { .. }
        ));

        // Replay rotates to pass 2 so no reading from pass 1 can reappear.
        let second = pass
            .observe(&state(ScheduledTransport::Playing, 2), false)
            .unwrap();
        let second_id = match second.consume() {
            crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
            other => panic!("expected unavailable new pass, got {other:?}"),
        };
        assert_eq!(second_id.pass, 2);

        // Completion also retires to Idle.
        assert!(
            pass.observe(&state(ScheduledTransport::Completed, 2), false)
                .is_none()
        );
        assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));

        // Powered live-input session stays Active across Parked and rotates on new run_token.
        let powered = pass
            .observe(&state(ScheduledTransport::Parked, 3), true)
            .unwrap();
        let powered_id = match powered.consume() {
            crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
            other => panic!("expected unavailable powered pass, got {other:?}"),
        };
        assert_eq!(powered_id.pass, 3);
        powered.publish(&window(2)).unwrap();
        let replayed = pass
            .observe(&state(ScheduledTransport::Playing, 4), true)
            .unwrap();
        let replayed_id = match replayed.consume() {
            crate::engine::MeterObservation::Unavailable { pass, .. } => pass,
            other => panic!("expected rotated pass on replay, got {other:?}"),
        };
        assert_eq!(replayed_id.pass, 4);

        // Live-only input observation publishes and invalidates defects.
        let mut live_state = EngineState {
            lifecycle: blue_host::engine::Lifecycle::Running,
            stop_reason: blue_host::engine::StopReason::None,
            engine_created: true,
            running: true,
            sample_frames: 64,
            sample_rate: 48_000.,
            ksmps: 64,
            sequence: 1,
            last_error: String::new(),
            pass_id: Some(1),
            csound_errors: None,
            meters: Some(window(3)),
            meters_unavailable: false,
            dynamic_meters: None,
            output: Vec::new(),
        };
        pass.observe_input(&mut live_state, &Log::default());
        assert!(matches!(
            replayed.consume(),
            crate::engine::MeterObservation::Data(frame) if frame.sequence == 3
        ));
        live_state.meters_unavailable = true;
        pass.observe_input(&mut live_state, &Log::default());
        assert!(matches!(
            replayed.consume(),
            crate::engine::MeterObservation::Unavailable { .. }
        ));

        // The observation that starts a new pass may carry readings of the old
        // one, so the new pass shows none of them and accepts the next window.
        let mut rotating = state(ScheduledTransport::Playing, 5);
        rotating.meters = Some(window(4));
        rotating.meters_unavailable = true;
        let log = Log::default();
        pass.deliver(&rotating, None, true, &log);
        let Metering::Active(fifth) = observation.lock().unwrap().meters.clone() else {
            panic!("expected an active pass");
        };
        match fifth.consume() {
            crate::engine::MeterObservation::Unavailable { pass, .. } => assert_eq!(pass.pass, 5),
            other => panic!("readings crossed into the new pass: {other:?}"),
        }
        assert!(
            !log.lock()
                .unwrap()
                .snapshot()
                .unwrap_or_default()
                .contains("unavailable")
        );
        let mut next = state(ScheduledTransport::Playing, 5);
        next.meters = Some(window(5));
        pass.deliver(&next, None, true, &log);
        assert_eq!(next.meters.as_ref().unwrap().sequence, 5);
        assert!(matches!(
            fifth.consume(),
            crate::engine::MeterObservation::Data(frame) if frame.sequence == 5
        ));

        // Teardown (Drop) invalidates and clears observation to Idle.
        drop(pass);
        assert!(matches!(observation.lock().unwrap().meters, Metering::Idle));
        assert!(matches!(
            replayed.consume(),
            crate::engine::MeterObservation::Unavailable { .. }
        ));
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn mixed_worker_refresh_waits_for_the_queued_scene_and_processes_stop() {
        check_mixed_worker_refresh(false);
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn mixed_worker_dispatches_cancel_and_scoped_stop_while_refresh_is_blocked() {
        check_mixed_worker_refresh(true);
    }

    fn check_mixed_worker_refresh(interrupt: bool) {
        use blue_data::project::{ClipsEdit, ClipsSlot, ProjectOperation};
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!(
                    "../../../../../rust/crates/blue-host/tests/fixtures/mixed-scene.blue"
                ),
                "mixed.blue",
                "mixed-worker"
            )
            .ok
        );
        let dir = tempfile::tempdir().unwrap();
        for name in ["take.wav", "echo.wav"] {
            crate::test_support::write_track_wave(&dir.path().join(name), 2048, -2048);
        }
        let options = blue_host::Options {
            audio_root: Some(dir.path().canonicalize().unwrap()),
            ..Default::default()
        };
        let (score, _, media) = blue_host::prepare_launcher(&doc, false, &options).unwrap();
        assert!(media.is_some());
        let scene = |grid| LauncherCommand::Scene {
            changes: ["take", "pulse", "echo"]
                .into_iter()
                .map(|id| LauncherChange::Play {
                    clip_id: id.into(),
                    entry: ClipEntry::FromStart,
                })
                .collect(),
            grid,
        };
        let (mut handle, pending, first) = channel(&doc, scene(ClipGrid::Immediate));
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let refresh = ClipRefreshChannel::new(cancelled.clone());
        handle.refresher = Some(ClipRefresher::spawn(refresh.clone()).unwrap());
        let config = Endpoint::open(&Runtime::default(), &token, true)
            .unwrap()
            .configure(token.clone(), None, None);
        let config = capture_config(config, Some(dir.path().join("mixed.pcm")));
        let published = handle.published.clone();
        let run = handle.latest.run;
        let requested = refresh.clone();
        let worker = spawn_worker("mixed-refresh", Arc::default(), move || {
            perform(
                (score, None, None, None, media),
                config,
                (run, false),
                &pending,
                &published,
                &cancelled,
                &Log::default(),
                Some(refresh),
            )
            .map_err(LauncherError::message)
        })
        .unwrap();
        let wait = |handle: &mut Handle, ready: &dyn Fn(&LauncherStatus) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                handle.refresh();
                if ready(&handle.latest) {
                    break;
                }
                assert!(
                    !worker.is_finished() && Instant::now() < deadline,
                    "{:?}",
                    handle.latest
                );
                thread::sleep(Duration::from_millis(5));
            }
        };
        let applied = |s: &LauncherStatus, id| {
            s.results
                .iter()
                .any(|entry| entry.request == id && entry.code == ClipResultCode::Applied)
        };
        wait(&mut handle, &|s| applied(s, first));
        let before = handle.latest.state.as_ref().unwrap().applied_wire_revision;
        let grid = if interrupt {
            ClipGrid::Bar
        } else {
            ClipGrid::Beat
        };
        let queued = handle.queue(&doc, scene(grid)).unwrap();
        wait(&mut handle, &|s| {
            s.state
                .as_ref()
                .is_some_and(|state| state.tracks.iter().any(|track| track.pending.is_some()))
        });
        handle.compiling.store(false, Ordering::Release);
        let mut player = Player::default();
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: token.clone(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let change = doc
            .submit(ProjectOperation::Clips(doc.clips_patch(
                ClipsEdit::SetClipText {
                    slot: ClipsSlot {
                        scene_id: "hit".into(),
                        group_id: "launcher".into(),
                        track_id: "keys".into(),
                    },
                    clip_id: "pulse".into(),
                    text: "i1 0 0.375 1500 0.125".into(),
                },
            )))
            .unwrap()
            .unwrap();
        assert!(
            player
                .reconcile(Some((&doc, change.inverse.live_edit().unwrap())))
                .is_none()
        );
        let handle = player.server.as_mut().unwrap().launcher.as_mut().unwrap();
        if interrupt {
            let frame = handle.latest.state.as_ref().unwrap().frame;
            let echo = handle
                .latest
                .bindings
                .iter()
                .find(|b| b.clip_id == "echo")
                .unwrap()
                .track_key;
            let blocked = |s: &LauncherStatus, count| {
                let state = s.state.as_ref().unwrap();
                !state.commands_in_flight
                    && state.frame > frame
                    && state.tracks.iter().filter(|t| t.pending.is_some()).count() == count
                    && !can_refresh_clips(state)
                    && state.applied_wire_revision == before
                    && s.clip_refresh_revision < doc.revision()
                    && requested.current(doc.revision())
                    && !requested.has_waiting()
            };
            // The refresh worker has taken the edit. The audio thread has
            // consumed the scene, but all three Tracks await the next bar.
            wait(handle, &|s| blocked(s, 3));
            let cancel = handle
                .queue(&doc, LauncherCommand::CancelTrack(queued, echo))
                .unwrap();
            wait(handle, &|s| {
                blocked(s, 2)
                    && s.results.iter().any(|r| {
                        r.request == cancel
                            && r.native_id.is_some()
                            && r.code == ClipResultCode::Cancelled
                    })
                    && s.state.as_ref().unwrap().tracks.iter().any(|t| {
                        t.track_key == echo
                            && t.pending.is_none()
                            && matches!(t.source, ClipSource::Clip(_))
                    })
            });
            // Stop the still-sounding recording without cancelling the two
            // surviving reservations or consuming the deferred edit.
            let stop = handle
                .queue(&doc, LauncherCommand::StopClip("echo".into()))
                .unwrap();
            wait(handle, &|s| {
                blocked(s, 2)
                    && applied(s, stop)
                    && s.state.as_ref().unwrap().tracks.iter().any(|t| {
                        t.track_key == echo
                            && t.pending.is_none()
                            && t.source == ClipSource::Stopped
                    })
            });
        }
        wait(handle, &|s| {
            let state = s.state.as_ref().unwrap();
            if state.tracks.iter().any(|track| track.pending.is_some()) {
                assert_eq!(state.applied_wire_revision, before);
                assert!(s.clip_refresh_revision < doc.revision());
            }
            applied(s, queued)
                && state.applied_wire_revision > before
                && s.clip_refresh_revision == doc.revision()
        });
        assert!(
            !handle.latest.clips_waiting,
            "{:?}",
            handle.latest.clip_notice
        );
        let stop = handle
            .queue(&doc, LauncherCommand::StopAll(ClipGrid::Immediate))
            .unwrap();
        wait(handle, &|s| applied(s, stop));
        token.store(true, Ordering::Release);
        worker.thread().unpark();
        worker.join().unwrap().unwrap();
    }

    #[test]
    fn mixed_loop_refresh_ignores_stale_work_and_never_unlocks_a_fresh_launch() {
        use blue_data::project::{
            BlueLiveEdit, BlueLiveSlot, ClipsEdit, ClipsSlot, HostReply, LiveEdit, ProjectOperation,
        };
        let xml =
            include_str!("../../../../../rust/crates/blue-host/tests/fixtures/mixed-scene.blue");
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "mixed.blue", "mixed-refresh").ok);
        assert!(doc.has_sound_object_loops());
        let (initial, _) = doc
            .prepare_audio_bin(false, &mut |_| {
                Ok(HostReply::Audio {
                    path: "/audio.wav".into(),
                    channels: 2,
                    sample_rate: 48000,
                    frames: 48000,
                })
            })
            .unwrap();
        let play = || LauncherCommand::Scene {
            changes: vec![LauncherChange::Play {
                clip_id: "pulse".into(),
                entry: ClipEntry::FromStart,
            }],
            grid: ClipGrid::Immediate,
        };
        let (mut handle, pending, _) = channel(&doc, play());
        pending.try_recv().unwrap();
        observe_run(&mut handle, 1);
        let owner = handle.latest.run;
        handle.compiling.store(false, Ordering::Release);
        let cancelled = Arc::new(AtomicBool::new(false));
        let refresh = ClipRefreshChannel::new(cancelled.clone());
        refresh.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
        handle.refresher = Some(ClipRefresher::spawn(refresh.clone()).unwrap());
        let mut player = Player::default();
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled,
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });
        let prepare = |player: &mut Player, doc: &ProjectDocument, kind: LiveEdit| {
            assert!(player.reconcile(Some((doc, kind))).is_none());
            assert!(!player.drop_held_live_edits());
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(item) = refresh.take_prepared() {
                    assert_eq!(item.document_revision, doc.revision());
                    break item;
                }
                assert!(Instant::now() < deadline, "mixed refresh never prepared");
                thread::yield_now();
            }
        };
        let edit = doc
            .submit(ProjectOperation::Clips(doc.clips_patch(
                ClipsEdit::SetClipText {
                    slot: ClipsSlot {
                        scene_id: "hit".into(),
                        group_id: "launcher".into(),
                        track_id: "keys".into(),
                    },
                    clip_id: "pulse".into(),
                    text: "i1 0 0.375 1500 0.125".into(),
                },
            )))
            .unwrap()
            .unwrap();
        let changed = prepare(&mut player, &doc, edit.inverse.live_edit().unwrap());
        assert_eq!(changed.batch.updates[0].events[0].pfields[3], 1500.);
        let mut graph = ClipGraphState::from_initial(&initial);
        let state = player.clips_status().unwrap().state.as_deref().unwrap();
        let candidate = graph.plan_batch(&changed.batch, state).candidate.unwrap();
        assert_eq!(candidate.score.clips.len(), initial.clips.len());
        for (before, after) in initial.clips.iter().zip(&candidate.score.clips) {
            if before.clip_id == "pulse" {
                assert_eq!(before.instance_id, after.instance_id);
                assert_eq!(after.events[0].pfields[3], 1500.);
            } else {
                assert_eq!(before, after);
            }
        }
        assert!(player.command_clips_for(&doc, owner, play()).is_err());
        let undo = doc.replay(&edit.inverse).unwrap();
        let restored = prepare(&mut player, &doc, undo.inverse.live_edit().unwrap());
        assert_eq!(restored.batch.updates[0].events[0].pfields[3], 750.);
        assert!(matches!(
            refresh
                .try_publish(&changed, || panic!("stale edit"))
                .unwrap(),
            refresh::Publication::Superseded
        ));
        // Adding and undoing a Live cell are both ManagedInput operations.
        // Neither may leave an older successful or refused snapshot current.
        let live = doc
            .submit(ProjectOperation::BlueLive(doc.blue_live_patch(
                BlueLiveEdit::Create {
                    slot: BlueLiveSlot { column: 0, row: 0 },
                },
            )))
            .unwrap()
            .unwrap();
        assert_eq!(live.inverse.live_edit(), Some(LiveEdit::ManagedInput));
        assert!(
            prepare(&mut player, &doc, live.inverse.live_edit().unwrap())
                .failure
                .is_some()
        );
        assert!(matches!(
            refresh
                .try_publish(&restored, || panic!("pre-Live snapshot"))
                .unwrap(),
            refresh::Publication::Superseded
        ));
        let note = doc
            .submit(ProjectOperation::Clips(doc.clips_patch(
                ClipsEdit::SetClipText {
                    slot: ClipsSlot {
                        scene_id: "hit".into(),
                        group_id: "launcher".into(),
                        track_id: "keys".into(),
                    },
                    clip_id: "pulse".into(),
                    text: "i1 0 0.375 1500 0.125".into(),
                },
            )))
            .unwrap()
            .unwrap();
        assert!(
            prepare(&mut player, &doc, note.inverse.live_edit().unwrap())
                .failure
                .is_some()
        );
        let undo_note = doc.replay(&note.inverse).unwrap();
        let refused = prepare(&mut player, &doc, undo_note.inverse.live_edit().unwrap());
        graph.record_publish_failure(
            refused.failure.unwrap(),
            refused.batch,
            refused.document_revision,
        );
        assert!(graph.waiting());
        assert!(graph.clip_notice().is_some());
        let undo_live = doc.replay(&live.inverse).unwrap();
        assert_eq!(undo_live.inverse.live_edit(), Some(LiveEdit::ManagedInput));
        let restored = prepare(&mut player, &doc, undo_live.inverse.live_edit().unwrap());
        assert!(restored.failure.is_none());
        assert_eq!(restored.batch.updates[0].events[0].pfields[3], 750.);
        assert!(!refresh.current(refused.document_revision));
        let plan = graph.plan_batch(
            &restored.batch,
            player.clips_status().unwrap().state.as_deref().unwrap(),
        );
        assert!(plan.candidate.is_none() && plan.over_limit.is_none());
        graph.set_refusals(plan.refusals, restored.document_revision);
        assert!(!graph.waiting());
        assert!(graph.clip_notice().is_none());
        player
            .command_clips_for(&doc, owner, LauncherCommand::StopAll(ClipGrid::Immediate))
            .unwrap();
        assert!(matches!(
            pending.try_recv().unwrap().command,
            LauncherCommand::StopAll(_)
        ));
        drop(player);
        assert!(matches!(
            refresh
                .try_publish(&restored, || panic!("retired session"))
                .unwrap(),
            refresh::Publication::Superseded
        ));
    }

    #[test]
    fn clip_edit_emits_no_next_play_notice_while_unrelated_waiting_edit_stays_marked() {
        use blue_data::project::{ClipsEdit, ClipsSlot, LiveEdit, ProjectOperation};

        let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>One</name><instrumentText>out oscil 0.2, p4</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks><track name="One" uniqueId="t1"/></tracks>
    </trackLayerGroup>
  </score>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>LoopOne</name><scoreText>i1 0 1 440</scoreText>
        </soundObject>
      </clip>
    </scene>
  </clips>
</blueData>"##;
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "clips.blue", "notice-test").ok);
        let (initial, _) = doc
            .prepare_clips(false, blue_data::project::ClipHost::default())
            .unwrap();
        let (mut handle, _, _) = channel(&doc, LauncherCommand::Power);
        observe_run(&mut handle, 1);
        handle.compiling.store(false, Ordering::Release);
        let cancelled = Arc::new(AtomicBool::new(false));
        let refresh_channel = ClipRefreshChannel::new(cancelled);
        refresh_channel.install_base(Arc::new(ClipGraphBase::from_prepared(&initial).unwrap()));
        handle.refresher = Some(ClipRefresher::spawn(refresh_channel.clone()).unwrap());

        let mut player = Player::default();
        player.compiled = Some(Compiled::stand_in(doc.document_id(), &doc.history_state()));
        player.server = Some(Run {
            schedule: None,
            audition: None,
            launcher: Some(handle),
            pause: None,
            cancelled: Arc::default(),
            current: Arc::default(),
            worker: None,
            latest: Observation::default(),
        });

        // Pure clip edit: NO next-Play notice, NOT out of date, queued on refresher.
        let slot = ClipsSlot {
            scene_id: "s1".into(),
            group_id: "group".into(),
            track_id: "t1".into(),
        };
        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: slot.clone(),
                clip_id: "c1".into(),
                text: "i1 0 1 880".into(),
            },
        )))
        .unwrap()
        .unwrap();
        assert!(player.reconcile(Some((&doc, LiveEdit::Clips))).is_none());
        assert!(!player.out_of_date(None));
        assert!(!player.test_log().contains("heard on the next Play"));

        let deadline = Instant::now() + Duration::from_secs(5);
        let prepared = loop {
            if let Some(item) = refresh_channel.take_prepared() {
                break item;
            }
            assert!(Instant::now() < deadline, "refresher timed out");
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(prepared.batch.updates[0].events[0].pfields[3], 880.);

        // Unrelated instrument body edit waits for next Play, does NOT block
        // subsequent clip note updates!
        let inst1 = doc.instrument_targets()[0].id.clone();
        let patch = doc.patch(
            None,
            blue_data::project::ProjectEdit {
                title: None,
                score_text: None,
                instrument: Some(blue_data::project::InstrumentEdit {
                    target: inst1,
                    text: "out oscil 0.3, p4".into(),
                    comment: None,
                    global_orc: None,
                    global_sco: None,
                    always_on: None,
                }),
            },
        );
        doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert!(player.reconcile(Some((&doc, LiveEdit::Compiled))).is_some());
        assert!(player.out_of_date(None));
        assert!(player.test_log().contains("heard on the next Play"));

        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot,
                clip_id: "c1".into(),
                text: "i1 0 1 660".into(),
            },
        )))
        .unwrap()
        .unwrap();
        assert!(player.reconcile(Some((&doc, LiveEdit::Clips))).is_none());
        assert!(player.out_of_date(None));
        let expected_rev = doc.revision();
        let deadline = Instant::now() + Duration::from_secs(5);
        let prepared = loop {
            if let Some(item) = refresh_channel.take_prepared()
                && item.document_revision >= expected_rev
            {
                break item;
            }
            assert!(Instant::now() < deadline, "refresher timed out");
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(prepared.batch.updates[0].events[0].pfields[3], 660.);

        // ClearCell classifies as LiveEdit::Stored and STILL triggers a refresh
        // so removed clips leave bindings and clear notices.
        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::ClearCell {
                slot: ClipsSlot {
                    scene_id: "s1".into(),
                    group_id: "group".into(),
                    track_id: "t1".into(),
                },
                expected: blue_data::project::ClipsExpected::Clip {
                    clip_id: "c1".into(),
                },
            },
        )))
        .unwrap()
        .unwrap();
        let clear_rev = doc.revision();
        player.reconcile(Some((&doc, LiveEdit::Stored)));
        let deadline = Instant::now() + Duration::from_secs(5);
        let cleared = loop {
            if let Some(item) = refresh_channel.take_prepared()
                && item.document_revision >= clear_rev
            {
                break item;
            }
            assert!(Instant::now() < deadline, "clear refresher timed out");
            thread::sleep(Duration::from_millis(5));
        };
        assert!(!cleared.batch.present_clip_ids.contains("c1"));
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn looping_clip_switches_pitch_at_repeat_while_other_track_and_one_shot_continue() {
        check_refresh_at_repeat(LoopSource::Generic);
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn literal_machine_refresh_at_repeat_keeps_other_track_and_one_shot() {
        check_refresh_at_repeat(LoopSource::Machine);
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn piano_roll_refresh_at_repeat_keeps_other_track_and_one_shot() {
        check_refresh_at_repeat(LoopSource::PianoRoll);
    }

    enum LoopSource {
        Generic,
        Machine,
        PianoRoll,
    }

    fn check_refresh_at_repeat(source: LoopSource) {
        let machine = matches!(source, LoopSource::Machine);
        use blue_data::project::{ClipsEdit, ClipsSlot, ProjectOperation};

        let edited = |name: &str, duration: &str, notes: &str| {
            let (kind, body) = if machine {
                (
                    "Machine",
                    format!(
                        r#"<timeBehavior>2</timeBehavior><outputMode>SCORE</outputMode>
                    <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
                    <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText>{notes}</noteText><commandLine/></scoreGeneration><comment/>"#
                    ),
                )
            } else {
                ("GenericScore", format!("<scoreText>{notes}</scoreText>"))
            };
            format!(
                r#"<soundObject type="blue.soundObject.{kind}">
                <subjectiveDuration>{duration}</subjectiveDuration><startTime>0</startTime>
                <name>{name}</name>{body}</soundObject>"#
            )
        };
        let looping = if matches!(source, LoopSource::PianoRoll) {
            r#"<soundObject type="blue.soundObject.PianoRoll">
                <name>Loop</name><subjectiveDuration>1</subjectiveDuration><timeBehavior>2</timeBehavior>
                <instrumentId>1</instrumentId>
                <noteTemplate>i &lt;INSTR_ID&gt; &lt;START&gt; &lt;DUR&gt; &lt;FREQ&gt;</noteTemplate>
                <pianoNote><start>0</start><duration>1</duration><octave>8</octave><scaleDegree>9</scaleDegree></pianoNote>
            </soundObject>"#.to_owned()
        } else {
            edited("Loop", "1", "i1 0 1 440")
        };
        let hit = edited("OneShot", "1.5", "i3 0 1.5 554");
        let xml = format!(
            r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps><channels>1</channels></projectProperties>
  <arrangement>
    <instrumentAssignment arrangementId="1" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>LoopInst</name><instrumentText>a1 poscil 0.25, p4
out a1</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="2" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>KeepInst</name><instrumentText>a1 poscil 0.15, p4
out a1</instrumentText>
      </instrument>
    </instrumentAssignment>
    <instrumentAssignment arrangementId="3" isEnabled="true">
      <instrument type="blue.orchestra.GenericInstrument">
        <name>OneShotInst</name><instrumentText>a1 poscil 0.20, p4
out a1</instrumentText>
      </instrument>
    </instrumentAssignment>
  </arrangement>
  <score>
    <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>
    <trackLayerGroup name="Tracks" uniqueId="group">
      <tracks>
        <track name="One" uniqueId="t1"/>
        <track name="Two" uniqueId="t2"/>
        <track name="Three" uniqueId="t3"/>
      </tracks>
    </trackLayerGroup>
  </score>
  <clips version="1">
    <scene id="s1" name="Scene 1" color="#404040">
      <clip id="c1" groupId="group" trackId="t1" mode="loop">
        {looping}
      </clip>
      <clip id="c2" groupId="group" trackId="t2" mode="loop">
        <soundObject type="blue.soundObject.GenericScore">
          <subjectiveDuration>2</subjectiveDuration><startTime>0</startTime>
          <name>Keep</name><scoreText>i2 0 2 330</scoreText>
        </soundObject>
      </clip>
      <clip id="c3" groupId="group" trackId="t3" mode="oneShot">
        {hit}
      </clip>
    </scene>
  </clips>
</blueData>"##
        );
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "live-refresh.blue", "engine-test").ok);
        let (score, _) = doc
            .prepare_clips(false, blue_data::project::ClipHost::default())
            .unwrap();
        let output = tempfile::tempdir().unwrap();
        let path = output.path().join("refresh.raw");
        let (mut handle, pending, _) = channel(
            &doc,
            LauncherCommand::Scene {
                changes: vec![
                    LauncherChange::Play {
                        clip_id: "c1".into(),
                        entry: ClipEntry::FromStart,
                    },
                    LauncherChange::Play {
                        clip_id: "c2".into(),
                        entry: ClipEntry::FromStart,
                    },
                    LauncherChange::Play {
                        clip_id: "c3".into(),
                        entry: ClipEntry::FromStart,
                    },
                ],
                grid: ClipGrid::Immediate,
            },
        );
        let cancelled = Arc::new(AtomicBool::new(false));
        let token = cancelled.clone();
        let refresh_channel = ClipRefreshChannel::new(cancelled.clone());
        let refresher = ClipRefresher::spawn(refresh_channel.clone()).unwrap();
        handle.refresher = Some(refresher);
        let config = Endpoint::open(&Runtime::default(), &token, true)
            .unwrap()
            .configure(token.clone(), None, None);
        let config = capture_config(config, Some(path.clone()));
        let published = handle.published.clone();
        let run = handle.latest.run;
        let log = Log::default();
        let worker_log = log.clone();
        let worker = spawn_worker("test-clip-refresh", Arc::default(), move || {
            perform(
                (score, None, None, None, None),
                config,
                (run, false),
                &pending,
                &published,
                &cancelled,
                &worker_log,
                Some(refresh_channel),
            )
            .map_err(LauncherError::message)
        })
        .unwrap();

        // Wait until all three clips are sounding.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            handle.refresh();
            if handle.latest.state.as_ref().is_some_and(|s| {
                s.tracks
                    .iter()
                    .filter(|t| matches!(t.source, ClipSource::Clip(_)))
                    .count()
                    == 3
            }) {
                break;
            }
            if worker.is_finished() {
                let result = worker.join();
                let messages = log.lock().unwrap().snapshot().unwrap_or_default();
                panic!("worker exited early: {result:?}\nlog:\n{messages}");
            }
            assert!(
                Instant::now() < deadline,
                "{:?}\nlog:\n{}",
                handle.latest,
                log.lock().unwrap().snapshot().unwrap_or_default()
            );
            thread::sleep(Duration::from_millis(10));
        }

        // Edit loop c1 from 440 -> 880 Hz and one-shot c3 from 554 -> 660 Hz mid-cycle.
        thread::sleep(Duration::from_millis(120));
        let slot = ClipsSlot {
            scene_id: "s1".into(),
            group_id: "group".into(),
            track_id: "t1".into(),
        };
        let edit = if matches!(source, LoopSource::PianoRoll) {
            ProjectOperation::ClipsPianoRoll(doc.clips_piano_roll_patch(
                slot,
                "c1".into(),
                blue_data::project::PianoRollEdit::MoveNote {
                    index: 0,
                    start: 0.,
                    octave: 9,
                    scale_degree: 9,
                },
            ))
        } else {
            ProjectOperation::Clips(doc.clips_patch(ClipsEdit::SetClipText {
                slot,
                clip_id: "c1".into(),
                text: "i1 0 1 880".into(),
            }))
        };
        doc.submit(edit).unwrap().unwrap();
        doc.submit(ProjectOperation::Clips(doc.clips_patch(
            ClipsEdit::SetClipText {
                slot: ClipsSlot {
                    scene_id: "s1".into(),
                    group_id: "group".into(),
                    track_id: "t3".into(),
                },
                clip_id: "c3".into(),
                text: "i3 0 1.5 660".into(),
            },
        )))
        .unwrap()
        .unwrap();
        handle.refresher.as_ref().unwrap().enqueue(&doc);

        let edit_rev = doc.revision();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            handle.refresh();
            if handle.latest.clip_refresh_revision >= edit_rev {
                break;
            }
            if worker.is_finished() {
                let result = worker.join();
                let messages = log.lock().unwrap().snapshot().unwrap_or_default();
                panic!("worker exited early during refresh: {result:?}\nlog:\n{messages}");
            }
            assert!(
                Instant::now() < deadline,
                "{:?}\nlog:\n{}",
                handle.latest,
                log.lock().unwrap().snapshot().unwrap_or_default()
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !handle.latest.clips_waiting,
            "{:?}",
            handle.latest.clip_notice
        );
        // Let the second repeat play past the 0.5 s wrap.
        thread::sleep(Duration::from_millis(1200));
        token.store(true, Ordering::Release);
        worker.thread().unpark();
        worker.join().unwrap().unwrap();

        let captured = std::fs::read(path).unwrap();
        assert_eq!(&captured[..8], b"BLUEMAST");
        let samples: Vec<f64> = captured[16..]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|chunk| f64::from_le_bytes(*chunk))
            .collect();
        let t0 = samples
            .iter()
            .position(|&s| s.abs() > 1e-4)
            .expect("non-silent audio");
        assert!(
            samples.len() >= t0 + 46_000,
            "too few samples: len={}, t0={t0}",
            samples.len()
        );
        let dft_mag = |slice: &[f64], freq: f64| -> f64 {
            let sr = 48_000.0;
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (i, &s) in slice.iter().enumerate() {
                let phase = 2.0 * std::f64::consts::PI * freq * (i as f64) / sr;
                re += s * phase.cos();
                im -= s * phase.sin();
            }
            (re * re + im * im).sqrt() / (slice.len() as f64)
        };
        let first_cycle = &samples[t0 + 2_000..t0 + 10_000];
        let second_cycle = &samples[t0 + 26_000..t0 + 34_000];
        assert!(
            dft_mag(first_cycle, 440.0) > 0.05,
            "missing 440 Hz in first cycle"
        );
        assert!(
            dft_mag(first_cycle, 330.0) > 0.03,
            "missing 330 Hz on Track 2"
        );
        assert!(
            dft_mag(first_cycle, 554.0) > 0.03,
            "missing 554 Hz one-shot"
        );
        assert!(
            dft_mag(first_cycle, 880.0) < 0.02,
            "unexpected 880 Hz in first cycle"
        );
        assert!(
            dft_mag(first_cycle, 660.0) < 0.02,
            "unexpected 660 Hz in first cycle"
        );
        for (idx, chunk) in samples[t0 + 22_000..t0 + 26_000].chunks(512).enumerate() {
            let peak = chunk.iter().map(|s| s.abs()).fold(0.0_f64, f64::max);
            assert!(
                peak > 0.05,
                "silence gap at repeat wrap chunk {idx}: {peak}"
            );
        }
        assert!(
            dft_mag(second_cycle, 880.0) > 0.05,
            "missing 880 Hz after repeat"
        );
        assert!(
            dft_mag(second_cycle, 440.0) < 0.02,
            "440 Hz still playing after repeat"
        );
        assert!(dft_mag(second_cycle, 330.0) > 0.03, "Track 2 stopped");
        assert!(
            dft_mag(second_cycle, 554.0) > 0.03,
            "one-shot did not finish at 554 Hz"
        );
        assert!(
            dft_mag(second_cycle, 660.0) < 0.02,
            "one-shot changed mid-play"
        );
        // The 1.5 beat one-shot ends at frame 36,000. Leave room for release.
        let after_hit = &samples[t0 + 38_000..t0 + 46_000];
        assert!(dft_mag(after_hit, 554.) < 0.02, "one-shot did not end");
        assert!(dft_mag(after_hit, 660.) < 0.02, "one-shot restarted");
        assert!(dft_mag(after_hit, 880.) > 0.05 && dft_mag(after_hit, 330.) > 0.03);
    }
}
