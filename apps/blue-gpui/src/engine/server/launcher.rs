//! The launcher uses the same Player run and exclusive project-engine lock
//! as Score playback. GPUI submits intents; this worker owns all engine I/O.
use super::{Endpoint, Observation, Run, spawn_worker};
use crate::engine::{Log, Player, capture, next_run};
use blue_data::project::{PreparedClipScore, ProjectDocument};
use blue_host::engine::{
    ClipChange, ClipEntry, ClipGrid, ClipResultCode, ClipSessionState, ClipSource, ClipTicket,
    DeliveryError, EngineConfig, EngineSession,
};
use gpui_kit::Context;
use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

const REQUESTS: usize = 32;
const REPORTS: usize = 64;

#[derive(Clone, Debug)]
pub(crate) enum LauncherChange {
    Play { clip_id: String, entry: ClipEntry },
    Stop(u32),
}

#[derive(Clone, Debug)]
pub(crate) enum LauncherCommand {
    Scene {
        changes: Vec<LauncherChange>,
        grid: ClipGrid,
    },
    StopClip(String),
    StopAll(ClipGrid),
    Cancel(u64),
    CancelTrack(u64, u32),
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
    pub(crate) instance_id: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct LauncherStatus {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) run: u64,
    pub(crate) state: Option<Arc<ClipSessionState>>,
    pub(crate) bindings: Arc<[LauncherBinding]>,
    pub(crate) results: Vec<LauncherResult>,
}

struct Job {
    id: u64,
    command: LauncherCommand,
}

pub(super) struct Handle {
    requests: SyncSender<Job>,
    published: Arc<Mutex<LauncherStatus>>,
    latest: LauncherStatus,
}

impl Handle {
    fn queue(
        &mut self,
        document: &ProjectDocument,
        command: LauncherCommand,
    ) -> Result<u64, String> {
        if document.document_id() != self.latest.document
            || document.revision() != self.latest.revision
        {
            return Err("The project changed. Start a new Clip performance.".into());
        }
        if self
            .latest
            .state
            .as_ref()
            .is_none_or(|state| state.run_token == 0)
        {
            return Err("The Clip performance is still starting.".into());
        }
        let id = next_run();
        self.requests
            .try_send(Job { id, command })
            .map_err(|error| match error {
                std::sync::mpsc::TrySendError::Full(_) => {
                    "The Clip engine is still handling earlier requests."
                }
                std::sync::mpsc::TrySendError::Disconnected(_) => "The Clip performance has ended.",
            })?;
        Ok(id)
    }

    pub(super) fn refresh(&mut self) {
        if let Ok(status) = self.published.lock() {
            self.latest = status.clone();
        }
    }
}

impl Player {
    pub(crate) fn start_clips(
        &mut self,
        document: ProjectDocument,
        cwd: Option<&Path>,
        first: LauncherCommand,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        if self.active() {
            return Err("Stop the current performance before starting a new Clip owner.".into());
        }
        self.failed = false;
        self.reset_messages();
        let (handle, pending, first_id) = channel(&document, first);
        let run = handle.latest.run;
        let published = handle.published.clone();
        let directory = cwd.map(Path::to_owned);
        let log = self.log.clone();
        let cancelled = Arc::<AtomicBool>::default();
        let token = cancelled.clone();
        #[cfg(test)]
        let capture_path = self.test_capture_path.clone();
        let worker = spawn_worker("blue-clip-launcher", self.generation.clone(), move || {
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let score = document
                .prepare_clip_score()
                .map_err(|error| error.to_string())?;
            if token.load(Ordering::Acquire) {
                return Ok(());
            }
            let config = Endpoint::open()?.configure(token.clone(), directory, None);
            #[cfg(test)]
            let config = capture_config(config, capture_path);
            perform(score, config, run, pending, published, &token, &log)
        })
        .map_err(|error| error.to_string())?;
        self.server = Some(Run {
            schedule: None,
            launcher: Some(handle),
            cancelled,
            current: Arc::default(),
            worker: Some(worker),
            latest: Observation::default(),
        });
        self.monitor_run(cx);
        cx.notify();
        Ok(first_id)
    }

    pub(crate) fn clips_active(&self) -> bool {
        self.clips_status().is_some()
    }

    pub(crate) fn clips_status(&self) -> Option<&LauncherStatus> {
        Some(&self.server.as_ref()?.launcher.as_ref()?.latest)
    }

    /// A callback must carry the owner observed when it captured its intent.
    pub(crate) fn command_clips_for(
        &mut self,
        document: &ProjectDocument,
        owner: u64,
        command: LauncherCommand,
    ) -> Result<u64, String> {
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
        let id = handle.queue(document, command)?;
        if let Some(worker) = &run.worker {
            worker.thread().unpark();
        }
        Ok(id)
    }
}

fn channel(document: &ProjectDocument, command: LauncherCommand) -> (Handle, Receiver<Job>, u64) {
    let latest = LauncherStatus {
        document: document.document_id().into(),
        revision: document.revision(),
        run: next_run(),
        state: None,
        bindings: Arc::from([]),
        results: vec![],
    };
    let (requests, worker) = sync_channel(REQUESTS);
    // A fresh queue always accepts its first command.
    let first_id = next_run();
    let _ = requests.try_send(Job {
        id: first_id,
        command,
    });
    (
        Handle {
            requests,
            published: Arc::new(Mutex::new(latest.clone())),
            latest,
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

fn perform(
    score: PreparedClipScore,
    config: EngineConfig,
    run: u64,
    pending: Receiver<Job>,
    published: Arc<Mutex<LauncherStatus>>,
    cancelled: &AtomicBool,
    log: &Log,
) -> Result<(), String> {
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
        })
        .collect();
    let startup_timeout = config.request_timeout;
    let mut session = match EngineSession::prepare_clips(config, &score, run) {
        Ok(session) => session,
        Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };
    let mut reports: VecDeque<Report> = VecDeque::new();
    let mut first = true;
    let mut confirmation = None;
    while !cancelled.load(Ordering::Acquire) {
        let state = match session.clips_state() {
            Ok(state) => state,
            Err(_) if cancelled.load(Ordering::Acquire) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        if !state.output.is_empty() {
            capture(state.output.as_slice(), log.clone());
        }
        observe(&mut reports, &state, log);
        if let Some(deadline) = confirmation {
            let report = reports.front().ok_or("Missing initial Clip request")?;
            if confirm_start(&report.result, state.run_token, Instant::now() < deadline)? {
                confirmation = None;
            }
        }
        status.results = reports.iter().map(|entry| entry.result.clone()).collect();
        status.state = Some(Arc::new(state));
        *published.lock().map_err(|_| "Clip observation failed")? = status.clone();
        if confirmation.is_some() {
            thread::park_timeout(Duration::from_millis(16));
            continue;
        }

        match pending.try_recv() {
            Ok(job) => {
                let initial = std::mem::take(&mut first);
                let result = submit(&mut session, &status, &reports, &job.command);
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
                        return Err(format!("{error} Start playback again."));
                    }
                    Err(error) if initial => {
                        return Err(error.to_string());
                    }
                    Err(error) => {
                        let message = error.to_string();
                        log.lock()
                            .map_err(|_| "Clip diagnostics failed")?
                            .notice(message.clone());
                        Report::failed(job.id, message)
                    }
                };
                if reports.len() == REPORTS
                    && let Some(index) =
                        reports.iter().position(|entry| finished(entry.result.code))
                {
                    reports.remove(index);
                }
                if reports.len() == REPORTS {
                    return Err("Too many unsettled Clip requests. Start playback again.".into());
                }
                reports.push_back(report);
            }
            Err(TryRecvError::Empty) => thread::park_timeout(Duration::from_millis(16)),
            Err(TryRecvError::Disconnected) => break,
        }
    }
    // Session drop joins and reaps the performer before releasing generation.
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

fn finished(code: ClipResultCode) -> bool {
    !matches!(code, ClipResultCode::Reserved | ClipResultCode::Ready)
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
    command: &LauncherCommand,
) -> Result<ClipTicket, DeliveryError> {
    let bind = |id: &str| {
        status
            .bindings
            .iter()
            .find(|binding| binding.clip_id == id)
            .ok_or_else(|| {
                DeliveryError::InvalidInput(format!("Clip {id} is unavailable in this graph."))
            })
    };
    match command {
        LauncherCommand::Scene { changes, grid } => {
            let changes = changes
                .iter()
                .map(|change| match change {
                    LauncherChange::Play { clip_id, entry } => {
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
            session.reserve_clip_changes(&changes, *grid, true)
        }
        LauncherCommand::StopClip(id) => {
            let binding = bind(id)?;
            session.stop_clip(binding.track_key, binding.instance_id)
        }
        LauncherCommand::StopAll(grid) => session.stop_all_clips(*grid),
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
            sample_rate: 48_000.,
            ksmps: 64,
            transport: blue_host::engine::ScheduledTransport::Parked,
            score_participating: false,
            tracks: vec![],
            results: vec![],
            effects: vec![],
            output: vec![],
        }));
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
        assert_eq!(pending.try_recv().unwrap().id, next);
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
            launcher: Some(new),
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
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and shared-host Csound; paced null backend"]
    fn launcher_worker_publishes_adoption_then_reaps_on_cancel() {
        let doc = document();
        let score = doc.prepare_clip_score().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("launcher.pcm");
        let (mut handle, pending, first) = channel(&doc, launch());
        let token = Arc::<AtomicBool>::default();
        let cancelled = token.clone();
        let config = Endpoint::open()
            .unwrap()
            .configure(token.clone(), None, None);
        let config = capture_config(config, Some(path.clone()));
        let published = handle.published.clone();
        let run = handle.latest.run;
        let worker = spawn_worker("test-clip-launcher", Arc::default(), move || {
            perform(
                score,
                config,
                run,
                pending,
                published,
                &cancelled,
                &Log::default(),
            )
        })
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let result = loop {
            handle.refresh();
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
}
