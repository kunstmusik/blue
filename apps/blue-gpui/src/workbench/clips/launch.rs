//! Clips controls project committed bins into commands for the current
//! Player owner. Only native snapshots show a Clip as queued or sounding.
use super::*;
use crate::engine::{LauncherBinding, LauncherChange, LauncherCommand, LauncherStatus};
use blue_data::project::{ClipLaunchMode, ClipLaunchQuantization, ClipsScene, ClipsTrack};
use blue_host::engine::{
    ClipEntry, ClipGrid, ClipPending, ClipResultCode, ClipSource, ClipTrackState,
    ScheduledTransport,
};
use std::collections::VecDeque;

#[derive(Clone)]
pub(super) struct LaunchFence {
    project: Scope,
    status: Option<Rc<LauncherStatus>>,
}

#[derive(Clone, Eq, PartialEq)]
pub(super) enum TransportAction {
    Bin(ClipsSlot),
    Scene(String),
    TrackStop(u32),
    StopAll,
    Cancel(u64),
    CancelTrack(u64, u32),
    PlayScore,
    Return(u32, bool),
    ReturnAll,
}

#[derive(Default)]
pub(super) struct Playback {
    pub(super) status: Option<Rc<LauncherStatus>>,
    pub(super) preparing: bool,
    started_run: Option<u64>,
    scenes: VecDeque<SceneRequest>,
    flights: Vec<Flight>,
    pub(super) error: Option<String>,
}

struct Flight {
    launches: bool,
    run: u64,
    request: u64,
    action: TransportAction,
}

struct SceneRequest {
    run: u64,
    request: u64,
    scene: String,
}

impl Playback {
    fn remember_scene(&mut self, run: u64, request: u64, scene: String) {
        // Match the launcher worker's bounded receipt buffer.
        const RETAINED_REQUESTS: usize = 64;
        if self.scenes.len() == RETAINED_REQUESTS {
            self.scenes.pop_front();
        }
        self.scenes.push_back(SceneRequest {
            run,
            request,
            scene,
        });
    }

    fn scene_request(&self, status: &LauncherStatus, scene: &str) -> Option<u64> {
        let state = status.state.as_ref()?;
        self.scenes.iter().rev().find_map(|origin| {
            if origin.run != status.run || origin.scene != scene {
                return None;
            }
            let result = status
                .results
                .iter()
                .find(|result| result.request == origin.request)?;
            state
                .tracks
                .iter()
                .any(|track| {
                    track
                        .pending
                        .is_some_and(|pending| result.native_id == Some(pending.command_id))
                })
                .then_some(origin.request)
        })
    }

    fn launch_in_flight(&self) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status
                .state
                .as_ref()
                .is_some_and(|state| state.run_token != 0)
                && self
                    .flights
                    .iter()
                    .any(|flight| flight.launches && flight.run == status.run)
        })
    }

    fn settle(&mut self, status: Option<&LauncherStatus>) -> bool {
        let before = self.flights.len();
        self.flights.retain(|flight| {
            let Some(current) = status.filter(|current| current.run == flight.run) else {
                return false;
            };
            let Some(result) = current.results.iter().find(|r| r.request == flight.request) else {
                return true;
            };
            if matches!(
                result.code,
                ClipResultCode::Ready | ClipResultCode::Reserved
            ) {
                return true;
            }
            // A successful, unrelated command cannot clear a launch refusal.
            if let Some(message) = &result.message {
                if let Some(error) = &mut self.error {
                    if !error.contains(message.as_str()) {
                        error.push(' ');
                        error.push_str(message);
                    }
                } else {
                    self.error = Some(message.clone());
                }
            }
            false
        });
        before != self.flights.len()
    }

    fn feedback(&self) -> Option<String> {
        let mut message = self
            .error
            .clone()
            .or_else(|| self.status.as_ref()?.clip_notice.clone())
            .or_else(|| self.preparing.then(|| "Preparing Clips…".into()));
        if self.launch_in_flight()
            && self.status.as_ref().is_some_and(|status| {
                self.flights.iter().any(|flight| {
                    flight.launches
                        && flight.run == status.run
                        && !status
                            .results
                            .iter()
                            .any(|result| result.request == flight.request)
                })
            })
        {
            let waiting = "Waiting to launch Clips…";
            match &mut message {
                Some(text) => {
                    text.push(' ');
                    text.push_str(waiting);
                }
                None => message = Some(waiting.into()),
            }
        }
        message
    }

    fn preparing_at(&self, status: Option<&LauncherStatus>) -> bool {
        status.is_some_and(|status| {
            self.started_run == Some(status.run)
                && status.state.as_ref().is_none_or(|s| s.run_token == 0)
        })
    }
}

fn track_in(status: Option<&LauncherStatus>, key: u32) -> Option<&ClipTrackState> {
    status?
        .state
        .as_ref()?
        .tracks
        .iter()
        .find(|track| track.track_key == key)
}

fn request_for(status: Option<&LauncherStatus>, native_id: u64) -> Option<u64> {
    status?
        .results
        .iter()
        .find_map(|result| (result.native_id == Some(native_id)).then_some(result.request))
}

fn binding_for<'a>(status: Option<&'a LauncherStatus>, clip: &str) -> Option<&'a LauncherBinding> {
    status?
        .bindings
        .iter()
        .find(|binding| binding.clip_id == clip)
}

fn instance_in(status: Option<&LauncherStatus>, clip: &str) -> Option<(u32, u64)> {
    let binding = binding_for(status, clip)?;
    Some((binding.track_key, binding.instance_id))
}

fn matching_track<'a>(
    status: Option<&'a LauncherStatus>,
    binding: &LauncherBinding,
) -> Option<(&'a ClipTrackState, u64)> {
    let tracks = &status?.state.as_ref()?.tracks;
    if let Some((track, id)) = tracks.iter().find_map(|track| match track.source {
        ClipSource::Clip(id) if binding.matches_instance(id) => Some((track, id)),
        _ => None,
    }) {
        return Some((track, id));
    }
    tracks.iter().find_map(|track| match track.pending {
        Some(pending) => match pending.source {
            ClipSource::Clip(id) if binding.matches_instance(id) => Some((track, id)),
            _ => None,
        },
        None => None,
    })
}

fn sounding_scene(scene: &ClipsScene, status: &LauncherStatus) -> Option<&'static str> {
    let state = status.state.as_ref()?;
    let matching = scene
        .cells
        .iter()
        .filter(|cell| {
            let ClipsCellContent::Clip { id, .. } = &cell.content else {
                return false;
            };
            binding_for(Some(status), id).is_some_and(|binding| {
                state.tracks.iter().any(|track| {
                    matches!(track.source, ClipSource::Clip(instance) if binding.matches_instance(instance))
                })
            })
        })
        .count();
    let sounding = state
        .tracks
        .iter()
        .filter(|track| matches!(track.source, ClipSource::Clip(_)))
        .count();
    if matching == 0 {
        None
    } else if matching == sounding {
        Some("Playing")
    } else {
        Some("Mixed")
    }
}

fn track_stop(
    track: &ClipTrackState,
    status: &LauncherStatus,
    grid: ClipGrid,
) -> Option<LauncherCommand> {
    if let Some(pending) = track
        .pending
        .filter(|pending| pending.source == ClipSource::Stopped)
    {
        return Some(LauncherCommand::CancelTrack(
            request_for(Some(status), pending.command_id)?,
            track.track_key,
        ));
    }
    // A new Stop supersedes an incoming launch on this Track. Cancelling
    // the launch would leave its current Clip sounding.
    Some(LauncherCommand::Scene {
        changes: vec![LauncherChange::Stop(track.track_key)],
        grid,
    })
}

#[derive(Debug, PartialEq)]
enum ActionState {
    Bin {
        instance: Option<u64>,
        track: Option<TrackActionState>,
    },
    Scene(Option<u64>, Vec<TrackActionState>),
    Track(Option<TrackActionState>),
    StopAll {
        ready: bool,
        preparing_clips: bool,
    },
    Cancel(Option<Vec<TrackActionState>>),
    PlayScore(Option<(ScheduledTransport, bool)>),
    ReturnTrack(Option<ScheduledTransport>, Option<TrackActionState>),
    ReturnAll(Option<ScheduledTransport>, Vec<TrackActionState>),
}

#[derive(Debug, PartialEq)]
struct TrackActionState {
    key: u32,
    activation: Option<(u64, u32)>,
    source: ClipSource,
    pending: Option<(ClipSource, u64)>,
}

fn track_action_state(status: &LauncherStatus, track: &ClipTrackState) -> TrackActionState {
    TrackActionState {
        key: track.track_key,
        activation: status.activations.get(&track.track_key).copied(),
        source: track.source,
        pending: track
            .pending
            .map(|pending| (pending.source, pending.command_id)),
    }
}

fn action_track(status: Option<&LauncherStatus>, key: u32) -> Option<TrackActionState> {
    Some(track_action_state(status?, track_in(status, key)?))
}

fn bin_action_state(status: Option<&LauncherStatus>, id: &str) -> ActionState {
    let binding = binding_for(status, id);
    let matched = binding.and_then(|binding| matching_track(status, binding));
    // A moved bin can still be sounding on its previous Track.
    ActionState::Bin {
        instance: binding.map(|binding| matched.map_or(binding.instance_id, |(_, id)| id)),
        track: binding.and_then(|binding| {
            action_track(
                status,
                matched.map_or(binding.track_key, |(track, _)| track.track_key),
            )
        }),
    }
}

#[derive(Default)]
pub(super) struct BinState {
    pub(super) playing: bool,
    pub(super) pending: Option<ClipPending>,
    pub(super) stopping: Option<ClipPending>,
    pub(super) phase: Option<f32>,
}

impl BinState {
    pub(super) fn verb(&self) -> &'static str {
        if self.pending.is_some() {
            "Cancel queued launch of"
        } else if self.playing {
            "Stop"
        } else {
            "Launch"
        }
    }
}

pub(super) fn timing_label(pending: ClipPending) -> String {
    let action = match pending.source {
        ClipSource::Clip(_) => "Launch queued",
        ClipSource::Stopped => "Stop queued",
        ClipSource::Score => "Return queued",
    };
    pending.crossing.map_or_else(
        || action.to_owned(),
        |crossing| {
            if crossing.pass == 0 {
                format!("{action} · Beat {:.2}", crossing.beat)
            } else {
                format!(
                    "{action} · Beat {:.2}, pass {}",
                    crossing.beat,
                    crossing.pass.saturating_add(1)
                )
            }
        },
    )
}

fn pending_for_request(
    status: Option<&LauncherStatus>,
    request: u64,
    key: Option<u32>,
) -> Option<u64> {
    let status = status?;
    let native = status
        .results
        .iter()
        .find(|item| item.request == request)?
        .native_id?;
    status
        .state
        .as_ref()?
        .tracks
        .iter()
        .any(|track| {
            key.is_none_or(|key| track.track_key == key)
                && track
                    .pending
                    .is_some_and(|pending| pending.command_id == native)
        })
        .then_some(native)
}

fn cancel_members(
    status: Option<&LauncherStatus>,
    request: u64,
    key: Option<u32>,
) -> Option<Vec<TrackActionState>> {
    let native = pending_for_request(status, request, key)?;
    let status = status?;
    Some(
        status
            .state
            .as_ref()?
            .tracks
            .iter()
            .filter(|track| key.is_none_or(|key| key == track.track_key))
            .filter(|track| track.pending.is_some_and(|p| p.command_id == native))
            .map(|track| track_action_state(status, track))
            .collect(),
    )
}

fn can_return(track: &ClipTrackState) -> bool {
    track
        .pending
        .map_or(track.source != ClipSource::Score, |pending| {
            pending.source != ClipSource::Score
        })
}

fn return_track_keys(status: &LauncherStatus) -> Vec<u32> {
    let Some(state) = &status.state else {
        return vec![];
    };
    // One native reservation supersedes the selected Tracks together.
    state
        .tracks
        .iter()
        .filter(|track| can_return(track))
        .map(|track| track.track_key)
        .collect()
}

fn grid(value: ClipLaunchQuantization) -> ClipGrid {
    match value {
        ClipLaunchQuantization::Bar => ClipGrid::Bar,
        ClipLaunchQuantization::Half => ClipGrid::Half,
        ClipLaunchQuantization::Quarter => ClipGrid::Beat,
        ClipLaunchQuantization::Eighth => ClipGrid::Eighth,
        ClipLaunchQuantization::Sixteenth => ClipGrid::Sixteenth,
        ClipLaunchQuantization::None => ClipGrid::Immediate,
    }
}

fn entry(value: ClipLaunchMode) -> ClipEntry {
    match value {
        ClipLaunchMode::TriggerFromStart => ClipEntry::FromStart,
        ClipLaunchMode::LegatoFromClip => ClipEntry::FromClip,
        ClipLaunchMode::LegatoFromProject => ClipEntry::FromProject,
    }
}

/// The performance's key for the Track in `column`. A performance numbers the
/// Tracks it compiled, which edits may since have moved. 0 is no Track of it.
pub(super) fn track_key(
    status: Option<&LauncherStatus>,
    tracks: &[ClipsTrack],
    column: usize,
) -> u32 {
    let Some(compiled) = status.and_then(|status| status.tracks.as_deref()) else {
        return column as u32 + 1;
    };
    tracks
        .get(column)
        .and_then(|track| {
            compiled
                .iter()
                .position(|(group, id)| *group == track.group_id && *id == track.track_id)
        })
        .map_or(0, |index| index as u32 + 1)
}

fn project_bin(track: &ClipTrackState, binding: &LauncherBinding) -> BinState {
    let playing =
        matches!(track.source, ClipSource::Clip(instance) if binding.matches_instance(instance));
    BinState {
        playing,
        pending: track.pending.filter(|pending| {
            matches!(pending.source, ClipSource::Clip(instance) if binding.matches_instance(instance))
        }),
        stopping: track.pending.filter(|pending| {
            playing && matches!(pending.source, ClipSource::Stopped | ClipSource::Score)
        }),
        phase: playing
            .then_some(track.phase_frames)
            .flatten()
            .map(|(phase, cycle)| (phase / cycle).clamp(0., 1.) as f32),
    }
}

fn scene_changes(
    status: Option<&LauncherStatus>,
    view: &ClipsSnapshot,
    scene: &ClipsScene,
) -> Vec<LauncherChange> {
    let entry = entry(view.launch_mode);
    scene
        .cells
        .iter()
        .filter_map(|cell| match &cell.content {
            ClipsCellContent::Clip { id, .. } => Some(LauncherChange::Play {
                clip_id: id.clone(),
                entry,
            }),
            ClipsCellContent::Stop => view
                .tracks
                .iter()
                .position(|track| {
                    track.group_id == cell.group_id && track.track_id == cell.track_id
                })
                .map(|column| track_key(status, &view.tracks, column))
                .filter(|&key| key > 0)
                .map(LauncherChange::Stop),
        })
        .collect()
}

fn same_feedback(old: &LauncherStatus, new: &LauncherStatus) -> bool {
    old.run == new.run
        && old.activations == new.activations
        && old.document == new.document
        && old.revision == new.revision
        && old.clip_notice == new.clip_notice
        && old.clips_waiting == new.clips_waiting
        && old.bindings.len() == new.bindings.len()
        && old.bindings.iter().zip(new.bindings.iter()).all(|(a, b)| {
            a.clip_id == b.clip_id
                && a.track_key == b.track_key
                && a.instance_id == b.instance_id
                && a.retained_instances == b.retained_instances
        })
        && match (&old.state, &new.state) {
            (Some(a), Some(b)) => {
                a.tracks == b.tracks
                    && a.transport == b.transport
                    && a.score_participating == b.score_participating
            }
            (None, None) => true,
            _ => false,
        }
        && old.results.len() == new.results.len()
        && old.results.iter().zip(&new.results).all(|(a, b)| {
            a.request == b.request
                && a.native_id == b.native_id
                && a.code == b.code
                && a.message == b.message
        })
}

impl Clips {
    pub(super) fn refresh_playback(&mut self, cx: &mut Context<Self>) {
        let player = self.player.read(cx);
        let latest = player.clips_status().filter(|status| {
            self.seen.as_ref().is_some_and(|(doc, revision)| {
                doc == &status.document && *revision == status.revision
            })
        });
        let preparing = self.playback.preparing_at(latest);
        self.playback
            .scenes
            .retain(|origin| latest.is_some_and(|status| status.run == origin.run));
        let mut changed = match (&self.playback.status, latest) {
            (Some(old), Some(new)) => !same_feedback(old, new),
            (None, None) => false,
            _ => true,
        };
        changed |= std::mem::replace(&mut self.playback.preparing, preparing) != preparing;
        // The view may still be catching up to an edit on this run.
        // Retire requests by the actual player run, not the visible revision.
        if self.playback.settle(player.clips_status()) {
            if latest.is_none() && !player.active() && player.failed {
                self.playback.error = player.messages().lines().next().map(str::to_owned);
            }
            changed = true;
        }
        if changed {
            self.playback.status = latest.cloned().map(Rc::new);
            cx.notify();
        }
    }

    pub(super) fn launch_fence(&self, project: &Scope) -> LaunchFence {
        LaunchFence {
            project: project.clone(),
            status: self.playback.status.clone(),
        }
    }

    pub(super) fn playback_message(&self) -> Option<String> {
        self.playback.feedback()
    }

    pub(super) fn track_feedback(&self, key: u32) -> Option<&ClipTrackState> {
        track_in(self.playback.status.as_deref(), key)
    }

    fn instance(&self, id: &str) -> Option<(u32, u64)> {
        instance_in(self.playback.status.as_deref(), id)
    }

    pub(super) fn cancel_request(&self, pending: ClipPending) -> Option<u64> {
        request_for(self.playback.status.as_deref(), pending.command_id)
    }

    pub(super) fn bin_feedback(&self, id: &str) -> BinState {
        let status = self.playback.status.as_deref();
        let Some(binding) = binding_for(status, id) else {
            return BinState::default();
        };
        let Some((track, _)) = matching_track(status, binding) else {
            return BinState::default();
        };
        project_bin(track, binding)
    }

    pub(super) fn preparing_clips(&self) -> bool {
        self.playback.preparing
    }

    pub(super) fn stop_all_available(&self) -> bool {
        if self.preparing_clips() || self.playback.launch_in_flight() {
            return true;
        }
        self.playback
            .status
            .as_ref()
            .and_then(|status| status.state.as_ref())
            .is_some_and(|state| {
                state.tracks.iter().any(|track| {
                    matches!(track.source, ClipSource::Clip(_))
                        || track
                            .pending
                            .is_some_and(|pending| matches!(pending.source, ClipSource::Clip(_)))
                })
            })
    }

    fn scene_pending(&self, scene: &ClipsScene) -> Option<u64> {
        self.playback
            .scene_request(self.playback.status.as_deref()?, &scene.id)
    }

    pub(super) fn scene_feedback(&self, scene: &ClipsScene) -> Option<&'static str> {
        if self.scene_pending(scene).is_some() {
            Some("Queued")
        } else {
            sounding_scene(scene, self.playback.status.as_deref()?)
        }
    }

    pub(super) fn paused(&self) -> bool {
        self.playback
            .status
            .as_ref()
            .and_then(|s| s.state.as_ref())
            .is_some_and(|s| s.transport == ScheduledTransport::Paused)
    }

    pub(super) fn scene_available(&self, scene: &ClipsScene) -> bool {
        if self.paused() {
            return self.scene_pending(scene).is_some();
        }
        scene.cells.iter().any(|cell| match &cell.content {
            ClipsCellContent::Clip { .. } => true,
            ClipsCellContent::Stop => self.rolling(),
        })
    }

    fn rolling(&self) -> bool {
        self.playback
            .status
            .as_ref()
            .and_then(|status| status.state.as_ref())
            .is_some_and(|state| state.transport == ScheduledTransport::Playing)
    }

    pub(super) fn track_stop_available(&self, key: u32) -> bool {
        if self.paused() {
            return self
                .track_feedback(key)
                .and_then(|track| track.pending)
                .is_some_and(|p| p.source == ClipSource::Stopped);
        }
        let participating = self
            .playback
            .status
            .as_ref()
            .and_then(|status| status.state.as_ref())
            .is_some_and(|state| state.score_participating);
        self.track_feedback(key).is_some_and(|track| {
            track.pending.is_some()
                || matches!(track.source, ClipSource::Clip(_))
                || (track.source == ClipSource::Score && participating)
        })
    }

    pub(super) fn play_score_action(&self, cx: &App) -> (&'static str, bool) {
        match self
            .playback
            .status
            .as_ref()
            .and_then(|status| status.state.as_ref())
        {
            Some(state) if state.transport == ScheduledTransport::Playing => (
                "Join Score",
                !state.score_participating
                    && self
                        .playback
                        .status
                        .as_ref()
                        .is_some_and(|s| s.score_end.is_some()),
            ),
            Some(state) => ("Play Score", state.transport == ScheduledTransport::Parked),
            None => ("Play Score", !self.player.read(cx).active()),
        }
    }

    pub(super) fn return_track_available(&self, key: u32) -> bool {
        !self.paused() && self.track_feedback(key).is_some_and(can_return)
    }

    pub(super) fn return_tracks(&self) -> Vec<u32> {
        if self.paused() {
            return Vec::new();
        }
        self.playback
            .status
            .as_deref()
            .map(return_track_keys)
            .unwrap_or_default()
    }

    fn playback_command(&self, action: &TransportAction) -> Option<LauncherCommand> {
        let view = self.snapshot.as_ref()?;
        let grid = grid(view.launch_quantization);
        let entry = entry(view.launch_mode);
        let command = match action {
            TransportAction::Bin(slot) => {
                let ClipsCellContent::Clip { id, .. } = self.cell(slot)? else {
                    return None;
                };
                let state = self.bin_feedback(id);
                if let Some(pending) = state.pending {
                    let track_key = binding_for(self.playback.status.as_deref(), id)
                        .and_then(|binding| {
                            matching_track(self.playback.status.as_deref(), binding)
                                .map(|(track, _)| track.track_key)
                        })
                        .or_else(|| self.instance(id).map(|(key, _)| key))?;
                    LauncherCommand::CancelTrack(self.cancel_request(pending)?, track_key)
                } else if state.playing {
                    LauncherCommand::StopClip(id.clone())
                } else if self.paused() {
                    return None;
                } else {
                    LauncherCommand::Scene {
                        changes: vec![LauncherChange::Play {
                            clip_id: id.clone(),
                            entry,
                        }],
                        grid,
                    }
                }
            }
            TransportAction::Scene(id) => {
                let scene = view.scenes.iter().find(|scene| &scene.id == id)?;
                if let Some(request) = self.scene_pending(scene) {
                    return Some(LauncherCommand::Cancel(request));
                }
                if !self.scene_available(scene) {
                    return None;
                }
                let changes = scene_changes(self.playback.status.as_deref(), view, scene);
                LauncherCommand::Scene { changes, grid }
            }
            TransportAction::TrackStop(track) => {
                if !self.track_stop_available(*track) {
                    return None;
                }
                track_stop(
                    self.track_feedback(*track)?,
                    self.playback.status.as_deref()?,
                    grid,
                )?
            }
            TransportAction::StopAll => LauncherCommand::StopAll(grid),
            TransportAction::Cancel(request) => LauncherCommand::Cancel(*request),
            TransportAction::CancelTrack(request, track) => {
                LauncherCommand::CancelTrack(*request, *track)
            }
            TransportAction::PlayScore => LauncherCommand::PlayScore,
            TransportAction::Return(track, immediate) => {
                if !self.return_track_available(*track) {
                    return None;
                }
                LauncherCommand::Return(
                    vec![*track],
                    if *immediate {
                        ClipGrid::Immediate
                    } else {
                        grid
                    },
                )
            }
            TransportAction::ReturnAll => {
                let tracks = self.return_tracks();
                if tracks.is_empty() {
                    return None;
                }
                LauncherCommand::Return(tracks, grid)
            }
        };
        Some(command)
    }

    fn action_state(
        &self,
        action: &TransportAction,
        status: Option<&LauncherStatus>,
    ) -> Option<ActionState> {
        Some(match action {
            TransportAction::Bin(slot) => {
                let ClipsCellContent::Clip { id, .. } = self.cell(slot)? else {
                    return None;
                };
                bin_action_state(status, id)
            }
            TransportAction::Scene(id) => {
                let view = self.snapshot.as_ref()?;
                let scene = view.scenes.iter().find(|scene| &scene.id == id)?;
                let request = status.and_then(|status| self.playback.scene_request(status, id));
                let tracks = if let Some(request) = request {
                    // A scene cancel affects only the remaining queued members.
                    cancel_members(status, request, None)?
                } else {
                    scene_changes(status, view, scene)
                        .into_iter()
                        .filter_map(|change| {
                            let key = match change {
                                LauncherChange::Stop(key) => key,
                                LauncherChange::Play { clip_id, .. } => {
                                    binding_for(status, &clip_id)?.track_key
                                }
                            };
                            action_track(status, key)
                        })
                        .collect()
                };
                ActionState::Scene(request, tracks)
            }
            TransportAction::TrackStop(key) => ActionState::Track(action_track(status, *key)),
            TransportAction::StopAll => ActionState::StopAll {
                ready: status
                    .and_then(|s| s.state.as_ref())
                    .is_some_and(|s| s.run_token != 0),
                preparing_clips: self.playback.preparing_at(status),
            },
            TransportAction::Cancel(request) => {
                ActionState::Cancel(cancel_members(status, *request, None))
            }
            TransportAction::CancelTrack(request, key) => {
                ActionState::Cancel(cancel_members(status, *request, Some(*key)))
            }
            TransportAction::PlayScore => ActionState::PlayScore(
                status
                    .and_then(|status| status.state.as_ref())
                    .map(|state| (state.transport, state.score_participating)),
            ),
            TransportAction::Return(track, _) => ActionState::ReturnTrack(
                status
                    .and_then(|status| status.state.as_ref())
                    .map(|state| state.transport),
                action_track(status, *track),
            ),
            TransportAction::ReturnAll => {
                let Some((status, state)) = status.zip(status.and_then(|s| s.state.as_ref()))
                else {
                    return Some(ActionState::ReturnAll(None, vec![]));
                };
                let tracks = state
                    .tracks
                    .iter()
                    .filter(|track| can_return(track))
                    .map(|track| track_action_state(status, track))
                    .collect();
                ActionState::ReturnAll(Some(state.transport), tracks)
            }
        })
    }

    pub(super) fn transport_action(
        &mut self,
        fence: &LaunchFence,
        action: TransportAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.current(&fence.project, window, cx) {
            return false;
        }
        let expected = fence.status.as_deref();
        let current = self.player.read(cx).clips_status();
        let actual = current.map(|status| status.run);
        let token = |s: Option<&LauncherStatus>| {
            s.and_then(|s| s.state.as_ref().map(|state| (s.run, state.run_token)))
        };
        let capture = self.action_state(&action, expected);
        let latest = self.action_state(&action, current);
        let cached = self.action_state(&action, self.playback.status.as_deref());
        let same_project = current.is_none_or(|status| {
            status.document == fence.project.document && status.revision == fence.project.revision
        });
        if !same_project
            || actual != expected.map(|status| status.run)
            || token(current) != token(expected)
            || token(current) != token(self.playback.status.as_deref())
            || capture != latest
            || cached != latest
        {
            files::alert("Playback changed. Try the Clip action again.", window, cx);
            return false;
        }
        if matches!(
            action,
            TransportAction::Cancel(_) | TransportAction::CancelTrack(..)
        ) && latest == Some(ActionState::Cancel(None))
        {
            return false;
        }
        if action == TransportAction::StopAll && self.playback.preparing_at(current) {
            self.player.update(cx, |player, cx| {
                player.stop();
                cx.notify();
            });
            self.refresh_playback(cx);
            return true;
        }
        let Some(mut command) = self.playback_command(&action) else {
            return false;
        };
        // A session that the project has moved on from is compiled again for
        // Play, and for a launch once it is silent.
        let directory = self.project.read(cx).directory();
        let player = self.player.read(cx);
        let parked = (player.clips_status())
            .and_then(|status| status.state.as_ref())
            .is_some_and(|state| state.transport == ScheduledTransport::Parked);
        let stale = actual.is_some() && player.out_of_date(directory);
        let restart = stale
            && parked
            && match &command {
                LauncherCommand::PlayScore => true,
                LauncherCommand::Scene { changes, .. } => changes
                    .iter()
                    .any(|change| matches!(change, LauncherChange::Play { .. })),
                _ => false,
            };
        // Sounding clips keep what they compiled, so the Score joins that.
        let joins_stale = stale && !restart && matches!(command, LauncherCommand::PlayScore);
        if restart {
            // The new session numbers the Tracks as the project has them now.
            let status = self.playback.status.take();
            let rebuilt = self.playback_command(&action);
            self.playback.status = status;
            let Some(rebuilt) = rebuilt else {
                return false;
            };
            command = rebuilt;
        }
        let origin_scene = match (&action, &command) {
            (TransportAction::Scene(scene), LauncherCommand::Scene { .. }) => Some(scene.clone()),
            _ => None,
        };
        let needs_commit = matches!(
            command,
            LauncherCommand::PlayScore | LauncherCommand::Return(..)
        ) || matches!(&command, LauncherCommand::Scene { changes, .. }
                if changes.iter().any(|change| matches!(change, LauncherChange::Play { .. })));
        if needs_commit
            && self
                .playback
                .flights
                .iter()
                .any(|flight| flight.action == action && Some(flight.run) == actual)
        {
            return false;
        }
        if needs_commit
            && (!self.project.read(cx).can_set_range(cx)
                || self.owner.upgrade().is_some_and(|owner| {
                    let owner = owner.read(cx);
                    owner.offline.is_some()
                        || owner.competing_project_draft(cx)
                        || owner.timeline_renaming(cx)
                }))
        {
            files::alert(
                "Apply or discard pending project edits before starting playback.",
                window,
                cx,
            );
            return false;
        }

        if matches!(command, LauncherCommand::PlayScore) && actual.is_none() {
            // Cold Score starts use the same compilation, fallback and
            // publication fences as the top-level Play command.
            if self.player.read(cx).active() {
                files::alert(
                    "Stop the current performance before playing Score.",
                    window,
                    cx,
                );
                return false;
            }
            let Some(owner) = self.owner.upgrade() else {
                return false;
            };
            let main = owner.read(cx).main_window;
            let play = |window: &mut Window, cx: &mut App| {
                if crate::window_content_id(window, cx) != Some(owner.entity_id()) {
                    return false;
                }
                owner.update(cx, |owner, cx| owner.toggle_csd(window, cx));
                true
            };
            // The Score preparation completion belongs to the main
            // Workbench window even when this launcher is detached.
            return if main == window.window_handle() {
                play(window, cx)
            } else {
                main.update(cx, |_, window, cx| play(window, cx))
                    .unwrap_or(false)
            };
        }

        // Only a compile prepares scripts. A running pass already has, and
        // one that is not the launcher's refuses the launch below.
        if restart || actual.is_none() && !self.player.read(cx).active() {
            let view = cx.weak_entity();
            let retry = (fence.clone(), action.clone());
            if !crate::script_permission::permit(
                &self.project,
                if restart && matches!(command, LauncherCommand::PlayScore) {
                    crate::script_permission::play_needs
                } else if restart {
                    crate::script_permission::restart_needs
                } else {
                    blue_data::project::ProjectDocument::clip_script_needs
                },
                window,
                cx,
                move |window, cx| {
                    let _ = view.update(cx, |view, cx| {
                        let directory = view.project.read(cx).directory();
                        let player = view.player.read(cx);
                        if !player.active() || player.out_of_date(directory) {
                            view.transport_action(&retry.0, retry.1, window, cx);
                        }
                    });
                },
            ) {
                return false;
            }
        }

        let result = self.player.update(cx, |player, cx| {
            let project = self.project.read(cx);
            let history = project
                .history()
                .ok_or("The Clip project is unavailable.")?;
            let document = history.document();
            let request = if let Some(run) = actual.filter(|_| !restart) {
                let request = player.command_clips_for(document, run, command)?;
                if joins_stale {
                    player.notify_clip_deferred();
                }
                request
            } else if restart {
                let directory = project.directory().map(std::path::Path::to_path_buf);
                let host = project.host_options().unwrap_or_default();
                let jar = project.launch_jar().map(std::path::Path::to_path_buf);
                let (_, request) = player.restart_clips(
                    document.clone(),
                    directory.as_deref(),
                    host,
                    jar.as_deref(),
                    (command, None),
                    cx,
                )?;
                request
            } else {
                let directory = project.directory().map(std::path::Path::to_path_buf);
                let host = project.host_options().unwrap_or_default();
                let jar = project.launch_jar().map(std::path::Path::to_path_buf);
                player.start_clips(
                    document.clone(),
                    directory.as_deref(),
                    host,
                    jar.as_deref(),
                    command,
                    cx,
                )?
            };
            let run = player
                .clips_status()
                .ok_or("There is no Clip performance.")?
                .run;
            cx.notify();
            Ok::<_, String>((run, request))
        });
        match result {
            Ok((run, request)) => {
                if actual != Some(run) {
                    self.playback.started_run = Some(run);
                }
                if let Some(scene) = origin_scene {
                    self.playback.remember_scene(run, request, scene);
                }
                if self.playback.flights.is_empty() {
                    self.playback.error = None;
                }
                self.playback.flights.push(Flight {
                    launches: needs_commit
                        && matches!(action, TransportAction::Bin(_) | TransportAction::Scene(_)),
                    run,
                    request,
                    action,
                });
                self.refresh_playback(cx);
                // A deferred launch can enable Stop All before native feedback.
                cx.notify();
                true
            }
            Err(error) => {
                files::alert(&error, window, cx);
                false
            }
        }
    }

    pub(super) fn keyboard_transport(
        &mut self,
        target: &Target,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if event.keystroke.modifiers != Modifiers::default() {
            return false;
        }
        let action = match (event.keystroke.key.as_str(), target) {
            ("space", Target::Scene(id)) => TransportAction::Scene(id.clone()),
            ("space", Target::Cell(slot))
                if matches!(self.cell(slot), Some(ClipsCellContent::Clip { .. })) =>
            {
                TransportAction::Bin(slot.clone())
            }
            ("escape", _) if self.preparing_clips() => TransportAction::StopAll,
            ("escape", Target::Scene(id)) => {
                let Some(scene) = self
                    .snapshot
                    .as_ref()
                    .and_then(|view| view.scenes.iter().find(|scene| &scene.id == id))
                else {
                    return false;
                };
                let Some(request) = self.scene_pending(scene) else {
                    return false;
                };
                TransportAction::Cancel(request)
            }
            ("escape", Target::Cell(slot)) => {
                let Some(ClipsCellContent::Clip { id, .. }) = self.cell(slot) else {
                    return false;
                };
                let Some(request) = self
                    .bin_feedback(id)
                    .pending
                    .and_then(|pending| self.cancel_request(pending))
                else {
                    return false;
                };
                let Some((key, _)) = self.instance(id) else {
                    return false;
                };
                TransportAction::CancelTrack(request, key)
            }
            _ => return false,
        };
        if !event.is_held
            && let Some(scope) = self.scope(window, cx)
        {
            self.transport_action(&self.launch_fence(&scope), action, window, cx);
        }
        cx.stop_propagation();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Flight, Playback, TransportAction, bin_action_state, can_return, grid, pending_for_request,
        project_bin, return_track_keys, scene_changes, sounding_scene, track_stop,
    };
    use crate::engine::{
        LauncherBinding, LauncherChange, LauncherCommand, LauncherResult, LauncherStatus,
    };
    use blue_data::project::ProjectDocument;
    use blue_host::engine::{
        ClipCrossing, ClipEntry, ClipGrid, ClipPending, ClipResultCode, ClipSessionState,
        ClipSource, ClipTrackState, ScheduledTransport,
    };
    use gpui_kit::{self as gpui, AppContext, TestAppContext};
    use std::{rc::Rc, sync::Arc};

    fn track(key: u32, source: ClipSource, pending: Option<(u64, ClipSource)>) -> ClipTrackState {
        ClipTrackState {
            track_key: key,
            source,
            pending: pending.map(|(command_id, source)| ClipPending {
                command_id,
                source,
                crossing: None,
            }),
            phase_frames: None,
        }
    }

    fn status(tracks: Vec<ClipTrackState>) -> LauncherStatus {
        LauncherStatus {
            input: Default::default(),
            powered: false,
            startup_confirmed: false,
            mode_hold: Default::default(),
            document: "project".into(),
            revision: 1,
            run: 7,
            ordinary: false,
            supports_shared_audition: false,
            audition_active: false,
            startup_instruments: Arc::from([]),
            score_clock: None,
            score_end: Some(16.),
            score_refused: None,
            clip_notice: None,
            clips_waiting: false,
            clip_refresh_revision: 1,
            state: Some(Arc::new(ClipSessionState {
                frame: 0,
                run_token: 1,
                beat: 0.,
                pass: 0,
                applied_revision: 1,
                applied_wire_revision: 2,
                limits: blue_host::engine::ClipLimits::default(),
                retained_clips: vec![],
                commands_in_flight: false,
                sample_rate: 48_000.,
                ksmps: 64,
                transport: ScheduledTransport::Playing,
                score_participating: false,
                audition_active: false,
                loop_range: None,
                tracks,
                results: vec![],
                effects: vec![],
                output: vec![],
                meters: None,
                meters_unavailable: false,
            })),
            tracks: None,
            activations: Arc::default(),
            bindings: [
                LauncherBinding {
                    clip_id: "low".into(),
                    track_key: 1,
                    instance_id: 11,
                    retained_instances: Arc::from([]),
                },
                LauncherBinding {
                    clip_id: "high".into(),
                    track_key: 2,
                    instance_id: 12,
                    retained_instances: Arc::from([]),
                },
                LauncherBinding {
                    clip_id: "short".into(),
                    track_key: 2,
                    instance_id: 13,
                    retained_instances: Arc::from([]),
                },
            ]
            .into(),
            results: vec![LauncherResult {
                request: 19,
                native_id: Some(31),
                code: ClipResultCode::Reserved,
                message: None,
            }],
        }
    }

    fn activation(frame: u64, key: u32) -> blue_host::engine::ClipEffect {
        use blue_host::engine::{ClipEffect, ClipMember, ClipReceipt};
        ClipEffect {
            sequence: frame,
            releases: 1,
            receipt: ClipReceipt {
                command_id: frame,
                code: ClipResultCode::Applied,
                reason_code: 0,
                frame_order: Some((frame, 0)),
                crossing: None,
                run_token: 1,
                members: vec![ClipMember {
                    track_key: key,
                    source: ClipSource::Clip(10 + u64::from(key)),
                    entry_beat: 0.,
                }],
                target_command: None,
            },
        }
    }

    #[gpui::test]
    fn a_delayed_clip_action_follows_only_its_applied_scene_members(cx: &mut TestAppContext) {
        use super::{Clips, ClipsSlot};
        let xml =
            include_str!("../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");
        let (_dir, shell, mut view) = crate::test_support::open_score(cx, xml, true);
        view.update(|_, cx| {
            let project = shell.read(cx).script_project().unwrap();
            let player = shell.read(cx).player.clone();
            let panel =
                cx.new(|cx| Clips::new(project, shell.downgrade(), player, Default::default(), cx));
            panel.update(cx, |clips, _| {
                let low = TransportAction::Bin(ClipsSlot {
                    scene_id: "loop".into(),
                    group_id: "launcher".into(),
                    track_id: "first".into(),
                });
                let scene = TransportAction::Scene("loop".into());
                let hit = TransportAction::Scene("hit".into());
                let tracks = vec![
                    track(1, ClipSource::Clip(11), None),
                    track(2, ClipSource::Clip(12), None),
                ];
                let mut current = status(tracks.clone());
                let poll = |tracks| Arc::try_unwrap(status(tracks).state.unwrap()).unwrap();
                let mut first = poll(tracks.clone());
                first.effects.push(activation(64, 1));
                current.observe_state(first);
                let captured = current.clone();
                // A fresh observation can lack both the effect and its retained receipt.
                let mut tick = poll(tracks.clone());
                tick.tracks[0].phase_frames = Some((256., 512.));
                current.observe_state(tick);
                let state = |action: &TransportAction, status: &LauncherStatus| {
                    clips.action_state(action, Some(status)).unwrap()
                };
                assert_eq!(state(&low, &captured), state(&low, &current));
                // Same instance, same phase, same run. Only Track 1 restarted.
                let mut applied = poll(tracks.clone());
                applied.effects.push(activation(128, 1));
                current.observe_state(applied);
                assert!(!super::same_feedback(&captured, &current));
                let mut later = poll(tracks.clone());
                later.results.push(activation(64, 1).receipt);
                let mut cancelled = activation(160, 2).receipt;
                cancelled.code = ClipResultCode::Cancelled;
                later.results.push(cancelled);
                current.observe_state(later);
                for action in [
                    &low,
                    &scene,
                    &TransportAction::TrackStop(1),
                    &TransportAction::Return(1, false),
                    &TransportAction::ReturnAll,
                ] {
                    assert_ne!(state(action, &captured), state(action, &current));
                }
                for action in [
                    &hit,
                    &TransportAction::TrackStop(2),
                    &TransportAction::Return(2, false),
                ] {
                    assert_eq!(state(action, &captured), state(action, &current));
                }
                // A publication drained the event. A retained result still identifies the new owner.
                let mut drained = poll(tracks);
                drained.results.push(activation(192, 2).receipt);
                current.observe_state(drained);
                assert_ne!(state(&hit, &captured), state(&hit, &current));

                clips
                    .playback
                    .remember_scene(current.run, 19, "loop".into());
                let pending = |key| {
                    track(
                        key,
                        ClipSource::Clip(10 + u64::from(key)),
                        Some((31, ClipSource::Clip(10 + u64::from(key)))),
                    )
                };
                current.observe_state(poll(vec![pending(1), pending(2)]));
                let queued = clips.action_state(&scene, Some(&current));
                let escape = TransportAction::Cancel(19);
                let queued_escape = clips.action_state(&escape, Some(&current));
                let remaining = vec![track(1, ClipSource::Clip(11), None), pending(2)];
                current.observe_state(poll(remaining.clone()));
                let partial = clips.action_state(&scene, Some(&current));
                assert_ne!(queued, partial);
                assert_ne!(queued_escape, clips.action_state(&escape, Some(&current)));
                let mut unrelated = poll(remaining);
                unrelated.effects.push(activation(256, 1));
                current.observe_state(unrelated);
                assert_eq!(partial, clips.action_state(&scene, Some(&current)));
                // Only the surviving member appears in the applied receipt.
                let mut played = poll(vec![
                    track(1, ClipSource::Clip(11), None),
                    track(2, ClipSource::Clip(12), None),
                ]);
                played.effects.push(activation(320, 2));
                let before = clips.action_state(&TransportAction::TrackStop(1), Some(&current));
                current.observe_state(played);
                assert_eq!(
                    before,
                    clips.action_state(&TransportAction::TrackStop(1), Some(&current))
                );
                assert_ne!(partial, clips.action_state(&scene, Some(&current)));
            });
        });
    }

    #[test]
    fn scene_commands_keep_empty_tracks_and_preserve_authored_stop_and_launch() {
        let input =
            include_str!("../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue")
                .replace(
                    "</soundObject>
      </clip>
    </scene>
  </clips>",
                    "</soundObject>
      </clip>
      <stop groupId=\"launcher\" trackId=\"first\"/>
    </scene>
  </clips>",
                );
        let mut document = ProjectDocument::default();
        let loaded = document.load_xml(&input, "clips.blue", "panel-launcher");
        assert!(loaded.ok, "{loaded:?}");
        let view = document.clips_snapshot().unwrap();
        let scene = view.scenes.iter().find(|scene| scene.id == "hit").unwrap();
        let changes = scene_changes(None, &view, scene);
        assert!(matches!(changes.as_slice(), [
            LauncherChange::Stop(1),
            LauncherChange::Play { clip_id, entry: ClipEntry::FromStart }
        ] if clip_id == "short"));
        assert_eq!(grid(view.launch_quantization), ClipGrid::Bar);

        let source = input.replace("<stop groupId=\"launcher\" trackId=\"first\"/>", "");
        assert!(
            document
                .load_xml(&source, "keep.blue", "panel-launcher-keep")
                .ok
        );
        let view = document.clips_snapshot().unwrap();
        let scene = view.scenes.iter().find(|scene| scene.id == "hit").unwrap();
        assert!(matches!(scene_changes(None, &view, scene).as_slice(), [
            LauncherChange::Play { clip_id, .. }
        ] if clip_id == "short"));
    }

    #[test]
    fn a_track_keeps_the_performance_key_it_was_compiled_with() {
        let track = |id: &str| super::ClipsTrack {
            group_id: "group".into(),
            track_id: id.into(),
            group_name: "Group".into(),
            track_name: id.into(),
        };
        let mut status = status(vec![]);
        status.tracks = Some(
            [("group", "a"), ("group", "b")]
                .map(|(group, id)| (group.to_owned(), id.to_owned()))
                .into(),
        );
        // Reordered and added to since the performance compiled.
        let tracks = [track("new"), track("b"), track("a")];
        let keys = [0, 1, 2].map(|column| super::track_key(Some(&status), &tracks, column));
        assert_eq!(keys, [0, 2, 1]);
    }

    #[test]
    fn pending_replacement_never_shows_as_playing_or_inherits_phase() {
        let track = ClipTrackState {
            track_key: 1,
            source: ClipSource::Clip(11),
            pending: Some(ClipPending {
                command_id: 9,
                source: ClipSource::Clip(12),
                crossing: Some(ClipCrossing {
                    frame: 64,
                    beat: 4.,
                    pass: 0,
                }),
            }),
            phase_frames: Some((24_000., 48_000.)),
        };
        let low = LauncherBinding {
            clip_id: "low".into(),
            track_key: 1,
            instance_id: 11,
            retained_instances: Arc::from([]),
        };
        let high = LauncherBinding {
            clip_id: "high".into(),
            track_key: 1,
            instance_id: 12,
            retained_instances: Arc::from([]),
        };
        let playing = project_bin(&track, &low);
        assert!(playing.playing);
        assert_eq!(playing.phase, Some(0.5));
        assert!(playing.pending.is_none());
        let queued = project_bin(&track, &high);
        assert!(!queued.playing);
        assert!(queued.phase.is_none());
        assert_eq!(queued.pending.unwrap().command_id, 9);
    }
    #[test]
    fn track_stop_supersedes_incoming_launch_and_cancels_only_its_own_pending_stop() {
        let pending_launch = track(1, ClipSource::Clip(11), Some((31, ClipSource::Clip(13))));
        let queued_stop = track(2, ClipSource::Clip(12), Some((31, ClipSource::Stopped)));
        let native = status(vec![pending_launch.clone(), queued_stop.clone()]);
        assert!(matches!(
            track_stop(&pending_launch, &native, ClipGrid::Bar),
            Some(LauncherCommand::Scene { changes, grid: ClipGrid::Bar })
                if matches!(changes.as_slice(), [LauncherChange::Stop(1)])
        ));
        assert!(matches!(
            track_stop(&queued_stop, &native, ClipGrid::Bar),
            Some(LauncherCommand::CancelTrack(19, 2))
        ));
        assert_eq!(pending_for_request(Some(&native), 19, Some(2)), Some(31));
        assert_eq!(pending_for_request(Some(&native), 19, Some(3)), None);
    }

    #[test]
    fn queued_scene_requires_that_scene_request_even_if_track_stops_match() {
        let mut playback = Playback::default();
        let native = status(vec![
            track(1, ClipSource::Clip(11), Some((31, ClipSource::Stopped))),
            track(2, ClipSource::Clip(12), Some((55, ClipSource::Clip(13)))),
        ]);
        assert_eq!(playback.scene_request(&native, "stops"), None); // unrelated Track/Stop All
        playback.remember_scene(6, 19, "stops".into());
        assert_eq!(playback.scene_request(&native, "stops"), None); // earlier native run
        playback.remember_scene(7, 19, "stops".into());
        assert_eq!(playback.scene_request(&native, "stops"), Some(19));
        assert_eq!(playback.scene_request(&native, "duplicate stops"), None);
        let replaced = status(vec![track(
            1,
            ClipSource::Clip(11),
            Some((55, ClipSource::Stopped)),
        )]);
        assert_eq!(playback.scene_request(&replaced, "stops"), None);
    }

    #[test]
    fn scene_is_mixed_only_when_a_different_scene_contributes_sounding_clips() {
        let input =
            include_str!("../../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue");
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(input, "clips.blue", "sounding-scenes").ok);
        let view = document.clips_snapshot().unwrap();
        let scene = view.scenes.iter().find(|scene| scene.id == "loop").unwrap();
        let hit = view.scenes.iter().find(|scene| scene.id == "hit").unwrap();
        let single = status(vec![
            track(1, ClipSource::Clip(11), None),
            track(2, ClipSource::Stopped, Some((31, ClipSource::Clip(13)))),
        ]);
        assert_eq!(sounding_scene(scene, &single), Some("Playing"));
        assert_eq!(sounding_scene(hit, &single), None);
        let mixed = status(vec![
            track(1, ClipSource::Clip(11), None),
            track(2, ClipSource::Clip(13), None),
        ]);
        assert_eq!(sounding_scene(scene, &mixed), Some("Mixed"));
        assert_eq!(sounding_scene(hit, &mixed), Some("Mixed"));
    }

    #[test]
    fn unrelated_stop_keeps_pending_launch_visible_and_does_not_clear_refusals() {
        let mut score = status(vec![track(1, ClipSource::Score, None)]);
        let flight = |request, action, launches| Flight {
            request,
            action,
            launches,
            run: score.run,
        };
        let mut playback = Playback {
            flights: vec![
                flight(42, TransportAction::Scene("a".into()), true),
                flight(43, TransportAction::Scene("b".into()), true),
                flight(44, TransportAction::TrackStop(2), false),
            ],
            status: Some(Rc::new(score.clone())),
            ..Default::default()
        };
        assert!(playback.launch_in_flight());
        assert_eq!(
            playback.feedback().as_deref(),
            Some("Waiting to launch Clips…")
        );
        score.results = vec![
            LauncherResult {
                request: 43,
                native_id: None,
                code: ClipResultCode::Rejected,
                message: Some("Clip unavailable.".into()),
            },
            LauncherResult {
                request: 44,
                native_id: Some(8),
                code: ClipResultCode::Applied,
                message: None,
            },
        ];
        assert!(playback.settle(Some(&score)));
        assert_eq!(playback.flights.len(), 1);
        assert!(playback.launch_in_flight());
        assert_eq!(
            playback.feedback().as_deref(),
            Some("Clip unavailable. Waiting to launch Clips…")
        );
        score.results.push(LauncherResult {
            request: 42,
            native_id: Some(9),
            code: ClipResultCode::Reserved,
            message: None,
        });
        playback.status = Some(Rc::new(score.clone()));
        assert!(!playback.settle(Some(&score)));
        assert_eq!(playback.feedback().as_deref(), Some("Clip unavailable."));
        assert!(playback.launch_in_flight());
        score.run += 1;
        assert!(playback.settle(Some(&score)));
        assert!(!playback.launch_in_flight());
    }

    #[test]
    fn stale_bin_press_and_score_owned_preparation_have_distinct_action_state() {
        let queued = status(vec![track(
            1,
            ClipSource::Stopped,
            Some((31, ClipSource::Clip(11))),
        )]);
        let sounding = status(vec![track(1, ClipSource::Clip(11), None)]);
        assert!(bin_action_state(Some(&queued), "low") != bin_action_state(Some(&sounding), "low"));
        let mut preparing = status(vec![]);
        Arc::get_mut(preparing.state.as_mut().unwrap())
            .unwrap()
            .run_token = 0;
        let mut playback = Playback::default();
        assert!(!playback.preparing_at(Some(&preparing)));
        playback.started_run = Some(preparing.run);
        assert!(playback.preparing_at(Some(&preparing)));
        preparing.state = None;
        assert!(playback.preparing_at(Some(&preparing)));
        assert!(!playback.preparing_at(Some(&sounding)));
    }
    #[test]
    fn return_controls_allow_tracks_before_join_without_skipping_queued_changes() {
        let stopped = track(1, ClipSource::Stopped, None);
        let clip = track(2, ClipSource::Clip(12), None);
        let pending = track(3, ClipSource::Clip(13), Some((31, ClipSource::Stopped)));
        assert!(can_return(&stopped));
        assert!(can_return(&clip));
        assert!(can_return(&pending));
        assert!(can_return(&track(
            4,
            ClipSource::Score,
            Some((32, ClipSource::Clip(14)))
        )));
        assert!(!can_return(&track(
            5,
            ClipSource::Stopped,
            Some((33, ClipSource::Score))
        )));
        let unjoined = status(vec![stopped.clone(), clip.clone()]);
        assert!(!unjoined.state.as_ref().unwrap().score_participating);
        assert_eq!(return_track_keys(&unjoined), vec![1, 2]);
        assert_eq!(
            return_track_keys(&status(vec![stopped, clip, pending])),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn bin_feedback_and_scene_status_track_retained_instances_after_edit_or_move() {
        use super::{ActionState, ClipsCellContent, ClipsScene, binding_for, matching_track};
        let mut s = status(vec![track(1, ClipSource::Clip(1), None)]);
        s.bindings = Arc::from([LauncherBinding {
            clip_id: "c1".into(),
            track_key: 3, // moved or rebound next launch
            instance_id: 2,
            retained_instances: Arc::from([1]),
        }]);
        let binding = binding_for(Some(&s), "c1").unwrap();
        let (matched_track, matched_id) = matching_track(Some(&s), binding).unwrap();
        assert_eq!(matched_track.track_key, 1);
        assert_eq!(matched_id, 1);
        let bin = project_bin(matched_track, binding);
        assert!(bin.playing);
        assert_eq!(
            bin_action_state(Some(&s), "c1"),
            ActionState::Bin {
                instance: Some(1),
                track: Some(super::track_action_state(&s, matched_track)),
            }
        );
        let scene = ClipsScene {
            id: "s1".into(),
            name: "Scene".into(),
            color: "#404040".into(),
            cells: vec![blue_data::project::ClipsCell {
                group_id: "g".into(),
                track_id: "t3".into(),
                content: ClipsCellContent::Clip {
                    id: "c1".into(),
                    name: "Clip".into(),
                    color: "#404040".into(),
                    mode: blue_data::project::ClipMode::OneShot,
                    object_type: "GenericScore".into(),
                    duration_beats: 2.,
                },
            }],
        };
        assert_eq!(sounding_scene(&scene, &s), Some("Playing"));
    }
}
