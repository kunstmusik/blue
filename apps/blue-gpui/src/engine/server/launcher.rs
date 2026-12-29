//! The launcher uses the same Player run and exclusive project-engine lock
//! as Score playback. GPUI submits intents; this worker owns all engine I/O.
mod refresh;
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
use blue_data::project::{
    EngineLiveState, EnginePlan, LiveMixerRoutingStartup, MeterBindingMap,
    PreparedAutomatedLauncher, PreparedClipScore, ProjectDocument, ScheduledScore,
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
                    initial: false,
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
                    initial: false,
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
            && self.latest.can_park()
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
                        self.latest.can_park()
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
                initial: false,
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
            if self.latest.ordinary {
                // The prepared Score took over before any Clip submission.
                self.transport_request = None;
                self.park_after_request = false;
            } else if let Some(id) = self.transport_request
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
                initial: false,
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

    pub(in crate::engine) fn refresh_restored_clips(&self, document: &ProjectDocument) {
        if let Some(refresher) = self
            .server
            .as_ref()
            .and_then(|run| run.launcher.as_ref())
            .and_then(|handle| handle.refresher.as_ref())
            // An incompatible layout can trigger a refusal before the
            // first eligible withdrawal. Include in-flight requests too.
            && refresher.requested() != 0
        {
            refresher.enqueue(document);
        }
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
        deferred: StartupEdit,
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
                let deferred = match unheard.take() {
                    Some((_, earlier)) if deferred != StartupEdit::Current => earlier.max(deferred),
                    _ => deferred,
                };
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
        let keep = matches!(
            first,
            LauncherCommand::PlayScore | LauncherCommand::Scene { .. }
        ) && !document.has_audio_bins()
            && crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        self.start_session(document, owner, (first, None), false, keep, cx)
    }

    pub(crate) fn start_mode_audio(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        host: blue_host::Options,
        launch_jar: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        self.start_session(
            document,
            (cwd, host, launch_jar),
            (LauncherCommand::Power, None),
            false,
            true,
            cx,
        )
    }

    fn start_session(
        &mut self,
        document: ProjectDocument,
        (cwd, host, launch_jar): (Option<&Path>, blue_host::Options, Option<&Path>),
        first: (LauncherCommand, Option<Arc<Recall>>),
        for_play: bool,
        keep: bool,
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
            .start_with_recall(first, self.generation.clone(), keep)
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
        let mode_owned = self
            .clips_status()
            .is_some_and(|s| s.mode_hold.get().is_some());
        let keep =
            mode_owned && crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        let powered = powered && (!mode_owned || keep);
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
            self.start_session(document, owner, (first, first_recall), for_play, keep, cx)?;
        let handle = (self.server.as_mut())
            .and_then(|run| run.launcher.as_mut())
            .ok_or("There is no Clip performance.")?;
        if powered {
            // The worker takes it as soon as the new session is up.
            request = next_run();
            let job = Job {
                initial: false,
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
        // Never trade away a scheduled writer, automation or a loop. A manual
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
            self.start_plan(
                (None, plan, runtime),
                bindings,
                (cwd, None),
                looping,
                meters,
                cx,
            );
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
        let keep = crate::settings::audio_mode(cx) == crate::settings::AudioMode::AlwaysOn;
        match startup.start_with_recall(
            (LauncherCommand::PlayScore, None),
            self.generation.clone(),
            keep,
        ) {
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
    #[cfg(test)]
    fn start(
        self,
        first: LauncherCommand,
        generation: Arc<Mutex<()>>,
    ) -> std::io::Result<(Run, u64)> {
        self.start_with_recall((first, None), generation, false)
    }

    fn start_with_recall(
        self,
        first: (LauncherCommand, Option<Arc<Recall>>),
        generation: Arc<Mutex<()>>,
        keep: bool,
    ) -> std::io::Result<(Run, u64)> {
        let (mut handle, pending, first_id) = channel_with_recall(&self.document, first, keep);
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
        // A Clip-first launch may add assignment publication to the exact
        // routed image it admits. Keep Score-first fallback ownership separate.
        let shared = (self.ordinary.is_none() && !self.for_play && !handle.audio_bin)
            .then(|| Schedule::launcher(&self.document, self.metering));
        let schedule = self
            .ordinary
            .as_ref()
            .and_then(|request| match &request.shared {
                Some(SharedRequest::Scheduled(_, schedule, _)) => Some(schedule.clone()),
                _ => None,
            })
            .or_else(|| shared.clone());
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
                shared,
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
        shared: Option<Schedule>,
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
            // A saved curve needs its own sealed, host-free admission. Neither
            // a plain launcher nor the input-only fallback can install it.
            let mut input_only = None;
            let automated = if self.ordinary.is_none()
                && !self.for_play
                && self.document.has_launch_items()
                && !self.document.has_audio_bins()
                && self.document.has_automated_send()
            {
                match self.document.prepare_automated_launcher(
                    self.metering,
                    blue_data::project::ClipHost {
                        cancelled: Some(token.clone()),
                        ..Default::default()
                    },
                ) {
                    Ok(prepared) if prepared.matches(&self.document) => Some(prepared),
                    Ok(_) => {
                        return Err(
                            "Saved Send automation belongs to another project revision.".into()
                        );
                    }
                    Err(error)
                        if token.load(Ordering::Acquire) || error.is_live_state_unavailable() =>
                    {
                        return Err(error.to_string().into());
                    }
                    Err(error) if powered => {
                        // No host session was attempted. An unsupported layout
                        // can still use explicit Power for managed input only.
                        input_only = Some(format!(
                            "Saved Send automation cannot launch Clips: {error}"
                        ));
                        None
                    }
                    Err(error) => {
                        return Err(format!(
                            "Cannot launch Clips with saved Send automation: {error}"
                        )
                        .into());
                    }
                }
            } else {
                None
            };
            let clips = if let Some(prepared) = &automated {
                Ok((prepared.score().clone(), prepared.plan().clone(), None))
            } else if let Some(reason) = &input_only {
                Err(reason.clone())
            } else if mixer_score.is_some() {
                // The ordinary compilation already used the project grants.
                // A second preparation must never invoke a host, even for a
                // script that appears only in a dormant bin.
                prepare_mixer_clips(&self.document, self.metering, &token)
                    .map(|(score, plan)| (score, Arc::new(plan), None))
            } else if powered && self.document.has_audio_bins() {
                Err("Stop Project Audio before launching an audio bin.".into())
            } else {
                blue_host::prepare_launcher(&self.document, self.metering, &options)
                    .map(|(score, plan, media)| (score, Arc::new(plan), media))
            };
            ran.store(true, Ordering::Release);
            if clips.is_err()
                && published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .powered
            {
                if token.load(Ordering::Acquire) {
                    return Ok(());
                }
                let scheduled = match input_only {
                    Some(reason) => Err(reason),
                    None => self
                        .document
                        .prepare_scheduled_score_with(self.metering)
                        .map_err(|error| error.to_string()),
                };
                let (score, live_plan) = match scheduled {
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
                                orchestra: None,
                                automated: None,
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
                if let Some(schedule) = &shared {
                    schedule.elect_input_only(&self.log)?;
                }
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
                let hold = published
                    .lock()
                    .map_err(|_| "Input observation failed.")?
                    .mode_hold
                    .clone();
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
                        if let Some(pass) = &meters {
                            queue.sync_meter_routes(&pass.current)?;
                        }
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
                        Err(TryRecvError::Empty)
                            if hold.get().is_some_and(|h| !h.load(Ordering::Acquire))
                                && live_delivery
                                    .as_ref()
                                    .is_none_or(|(_, queue, _)| !queue.has_pending())
                                && input.suspend_if_idle() =>
                        {
                            return Ok(());
                        }
                        Err(_) => {}
                    }
                    thread::park_timeout(Duration::from_millis(8));
                }
                return Ok(());
            }
            let (score, plan, media) = clips.map_err(LauncherError::Unavailable)?;
            let controls = if let Some(prepared) = &automated {
                Some(Controls {
                    orchestra: None,
                    automated: Some((&self.document, prepared)),
                    routing: Some((prepared.routing().clone(), prepared.state().clone())),
                    inserts: None,
                    require_routing: true,
                    plan,
                    state: prepared.state().as_ref().clone(),
                    hand_over: hand_over.clone(),
                })
            } else if media.is_none() {
                let clips_first = self.ordinary.is_none() && !self.for_play;
                let routing = if let Some(request) = mixer_score {
                    Some(score_routing(&self.document, &request.plan, &score, &plan)?)
                } else if clips_first {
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
                // A saved delay needs its exact retained site. It cannot
                // replace a Score-first writer or serve as a cold insert.
                let routing = match routing {
                    None if clips_first => shared_layout(
                        &self.document,
                        &plan,
                        self.document
                            .prepare_shared_delay_mixer_routing(&score, &plan),
                    )?,
                    layout => layout,
                };
                Some(Controls {
                    orchestra: shared.map(|schedule| (&self.document, schedule)),
                    inserts,
                    routing,
                    require_routing: mixer_score.is_some(),
                    automated: None,
                    plan,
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
    channel_with_recall(document, (command, None), false)
}

fn channel_with_recall(
    document: &ProjectDocument,
    (command, recall): (LauncherCommand, Option<Arc<Recall>>),
    keep: bool,
) -> (Handle, Receiver<Job>, u64) {
    let latest = LauncherStatus {
        input: Port::for_document(document),
        powered: matches!(command, LauncherCommand::Power),
        startup_confirmed: false,
        mode_hold: Arc::new(if keep {
            OnceLock::from(AtomicBool::new(true))
        } else {
            OnceLock::new()
        }),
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
    // A powered worker reports Parked before dispatch and while awaiting
    // confirmation. Stop must follow that first request onto its new token.
    let transport_request = (keep && !latest.powered).then_some(first_id);
    let _ = requests.try_send(Job {
        initial: true,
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
            transport_request,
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

// A host capability refusal is guaranteed to precede performance. No
// ambiguous failure may cause another attempt against the same output.
fn try_voice<T>(
    result: Result<T, EngineError>,
    cancelled: &AtomicBool,
) -> Result<Option<T>, EngineError> {
    match result {
        Err(EngineError::UnsupportedCapability(_)) if !cancelled.load(Ordering::Acquire) => {
            Ok(None)
        }
        result => result.map(Some),
    }
}

fn shared_bank(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
    plan: &EnginePlan,
    layout: &LiveMixerRoutingStartup,
) -> Result<Option<blue_data::project::SharedOrchestraBank>, EngineError> {
    match doc.prepare_shared_orchestra_bank(score, plan, layout) {
        Ok(bank) => Ok(Some(bank)),
        Err(error) if error.is_live_state_unavailable() => {
            Err(EngineError::InvalidInput(error.to_string()))
        }
        Err(_) => Ok(None),
    }
}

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
type Performance<'a> = (
    PreparedClipScore,
    Option<(f64, f64)>,
    Option<Pass>,
    Option<Controls<'a>>,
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
    (score, saved_loop, mut meters, controls, media): Performance<'_>,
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
    let automated = controls.as_ref().and_then(|c| c.automated);
    let mut orchestra = None;
    let mut admission = if let Some((_, prepared)) = automated {
        if !plan
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, prepared.plan()))
            || !routing.as_ref().is_some_and(|(layout, state)| {
                Arc::ptr_eq(layout, prepared.routing()) && Arc::ptr_eq(state, prepared.state())
            })
            || media.is_some()
            || for_play
        {
            return Err("Saved Send automation needs its original shared layout.".into());
        }
        EngineSession::prepare_automated_launcher(config.clone(), prepared, run, saved_loop)
    } else if let (Some(plain), Some(plan)) = (&routing, plan.as_deref()) {
        let inserts = controls.as_ref().and_then(|c| c.inserts.as_ref());
        let (admitted, result) = admit_shared_layout(plain, inserts, cancelled, |layout| {
            // Keep the insert-capable bank first. A definite voice refusal
            // retries this exact routing image before considering another.
            if let Some((doc, schedule)) = controls.as_ref().and_then(|c| c.orchestra.as_ref())
                && let Some(bank) = shared_bank(doc, &score, plan, layout)?
                && let Some(session) = try_voice(
                    EngineSession::prepare_clips_with_orchestra_bank(
                        config.clone(),
                        &score,
                        plan,
                        layout,
                        &bank,
                        run,
                        saved_loop,
                    ),
                    cancelled,
                )?
            {
                orchestra = Some((schedule.clone(), bank));
                return Ok(session);
            }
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
        // Retention is optional for Play and Launch. Negotiate input first,
        // preserving ordinary playback on engines without that capability.
        status.powered |= status.mode_hold.get().is_some();
        Some(performer(status.input.clone(), &score))
    } else if status.powered {
        return Err("Project Audio requires managed note input in Blue Engine.".into());
    } else {
        None
    };
    // Hand the UI the running controls. Edits made since the compile follow.
    let mut live = if let Some(controls) = controls {
        let plan = plan.unwrap_or(controls.plan);
        if routing.is_some() {
            queue.seed_shared_controls(&session)?;
        }
        let mut delivery = crate::engine::live::Delivery::default();
        if let Some((doc, prepared)) = automated {
            if cancelled.load(Ordering::Acquire) {
                return Ok(());
            }
            delivery.accept_startup_curve(&queue, doc, prepared)?;
        }
        controls
            .hand_over
            .publish(plan.clone(), controls.state, queue.clone(), routing)?;
        Some((plan, delivery))
    } else {
        None
    };
    let mut failed = FailedEffects::default();
    let mut reports: VecDeque<Report> = VecDeque::new();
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
    let assignment = if let Some((schedule, bank)) = orchestra {
        schedule.install_shared(bank)?;
        Some(schedule)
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
            if let Some(pass) = &meters {
                queue.sync_meter_routes(&pass.current)?;
            }
        }
        if let Some(schedule) = &assignment
            && schedule.deliver_shared(&mut session, cancelled, log)?
        {
            // Compilation can outlive the transport observation. Repoll
            // before submitting a Clip refresh, launch or audition against it.
            continue;
        }
        if let Some(input) = &mut input {
            input.pump(&mut session, log)?;
        }
        observe(&mut reports, &state, log);
        if let Some(deadline) = confirmation {
            let report = reports.front().ok_or("Missing initial Clip request")?;
            if status.observe_start(&report.result, state.run_token, Instant::now() < deadline)? {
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
        // A preference change can retain a ready managed performance without
        // recompiling it or disturbing the transport token.
        status.powered |= input.is_some() && status.mode_hold.get().is_some();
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
                let initial = job.initial;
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
            // The startup job is queued before spawning the worker. An
            // empty inbox and no deferred launches cover cancellation too.
            Dispatch::Idle
                if launches.is_empty()
                    && status
                        .mode_hold
                        .get()
                        .is_some_and(|hold| !hold.load(Ordering::Acquire))
                    && status.audition_fence().is_some()
                    && status.state.as_ref().is_some_and(|s| !s.commands_in_flight)
                    && !queue.has_pending()
                    && input.as_ref().is_some_and(Performer::suspend_if_idle) =>
            {
                break;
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
mod tests;
