//! What an allowed MCP tool does to one workbench: the same commands as the
//! user's, with every question for the user turned into a refusal.
use super::{
    Command, EditOwner, Playback, ProjectEditor, Workbench, control_summary::state_id, offline,
};
use crate::controls::permission;
use crate::engine::{Gate, Recall};
use crate::script_permission::{permitted_unattended, play_needs};
use blue_data::project::ScriptKind;
use blue_host::engine::{ClipResultCode, ScheduledTransport};
use blue_host::mcp::{
    ChangeRequest, Failure,
    edit::{self, Action, Change, Edit, Permission},
    inspect,
};
use gpui_kit::{component::WindowExt as _, *};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const PLAYBACK_POLL: Duration = Duration::from_millis(25);

/// A request that either of two threads may answer, once.
type Reply = Arc<Mutex<Option<ChangeRequest>>>;

fn answer(reply: &Reply, result: Result<Value, Failure>) {
    resolve(reply, result, ChangeRequest::respond);
}

// Poison allows disposal only. Never use the recovered request as authority
// or its caller's result as confirmation. Release the guard before sending.
fn resolve<T>(
    slot: &Mutex<Option<T>>,
    result: Result<Value, Failure>,
    respond: impl FnOnce(T, Result<Value, Failure>),
) {
    let (request, result) = match slot.lock() {
        Ok(mut guard) => (guard.take(), result),
        Err(poison) => {
            let request = poison.into_inner().take();
            (
                request,
                Err(Failure::new(
                    "CANCELLED",
                    "The MCP reply failed. Check the action's outcome in Blue.",
                )),
            )
        }
    };
    if let Some(request) = request {
        respond(request, result);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ReplyState {
    Waiting,
    Answered,
    Cancel,
    Poisoned,
}

fn reply_state<T>(
    slot: &Mutex<Option<T>>,
    revoked: &AtomicBool,
    cancelled: fn(&T) -> bool,
) -> ReplyState {
    let Ok(guard) = slot.lock() else {
        return ReplyState::Poisoned;
    };
    match guard.as_ref() {
        None => ReplyState::Answered,
        Some(request) if !revoked.load(Ordering::Acquire) && !cancelled(request) => {
            ReplyState::Waiting
        }
        Some(_) => ReplyState::Cancel,
    }
}

// Healthy cancellation still needs the worker's publication outcome. After
// poison there may be no worker left to report, so retire the caller here.
fn watch_render_reply(state: ReplyState, cancel: impl FnOnce(), retire: impl FnOnce()) -> bool {
    match state {
        ReplyState::Waiting => return true,
        ReplyState::Answered => (),
        ReplyState::Cancel => cancel(),
        ReplyState::Poisoned => {
            cancel();
            retire();
        }
    }
    false
}

/// A join that a tool asked for.
struct Join {
    run: u64,
    request: u64,
    recall: Arc<Recall>,
    revoked: Arc<AtomicBool>,
}

/// Whether the permission still stands and the client still waits.
fn gate(reply: &Reply, revoked: &Arc<AtomicBool>) -> Gate {
    let (reply, revoked) = (reply.clone(), revoked.clone());
    Arc::new(move || reply_state(&reply, &revoked, ChangeRequest::cancelled) == ReplyState::Waiting)
}

/// Why an action that was on its way has been given up.
fn gave_up(revoked: &AtomicBool) -> Failure {
    if revoked.load(Ordering::Acquire) {
        Failure::new("ACCESS_DENIED", "The permission for this action ended.")
    } else {
        Failure::new("CANCELLED", "The MCP request was cancelled.")
    }
}

fn busy(message: &str) -> Failure {
    Failure::new("BUSY", message)
}

fn started(receipt: Value, status: &str) -> Value {
    json!({"receipt": receipt, "status": status, "playing": true})
}

fn engine_unavailable() -> Failure {
    Failure::new(
        "ENGINE_UNAVAILABLE",
        "The Blue Csound engine is unavailable for timeline playback.",
    )
}

fn scripts_not_allowed() -> Failure {
    Failure::new(
        "EXECUTION_REQUIRED",
        "The project's scripts are not allowed to run. Allow them in Blue first.",
    )
}

impl Workbench {
    fn control_editor(&self) -> Result<&Entity<ProjectEditor>, Failure> {
        match &self.playback {
            Playback::Project(editor) => Ok(editor),
            _ => Err(inspect::no_project()),
        }
    }

    pub(crate) fn control_project_name(&self, cx: &App) -> String {
        self.control_editor()
            .ok()
            .and_then(|editor| editor.read(cx).path())
            .and_then(|path| path.file_name())
            .map_or_else(
                || "Untitled".into(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    /// What names the project across the server run.
    pub(crate) fn control_project_keys(&self, cx: &App) -> Vec<String> {
        (self.control_editor()).map_or_else(|_| Vec::new(), |editor| editor.read(cx).control_keys())
    }

    fn control_receipt(&self, cx: &App) -> Result<Value, Failure> {
        let history = self
            .control_editor()?
            .read(cx)
            .history()
            .ok_or_else(inspect::no_project)?;
        Ok(inspect::receipt(history.document(), &state_id(history)))
    }

    /// Why the call cannot act on the project as it is now. A client's stale
    /// receipt, an open dialog or an unapplied editor refuses it.
    pub(crate) fn control_check(
        &self,
        change: &Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Failure> {
        let history = self
            .control_editor()?
            .read(cx)
            .history()
            .ok_or_else(inspect::no_project)?;
        change
            .expected
            .check(history.document(), &state_id(history))?;
        // Stopping is safe at any time.
        if change.action == Action::Stop {
            return Ok(());
        }
        let current = window.window_handle();
        let mut dialog = window.has_active_dialog(cx);
        for frame in self.control_frames() {
            dialog |= frame != current
                && frame
                    .update(cx, |_, window, cx| window.has_active_dialog(cx))
                    .unwrap_or(false);
        }
        let editor = self.control_editor()?.read(cx);
        if dialog
            || editor.prompt_active()
            || editor.script_prompt_open()
            || self.picking
            || self.clips_modal.active()
        {
            return Err(busy(
                "Blue is showing a dialog. Close it in Blue and try again.",
            ));
        }
        let player = self.player.read(cx);
        if matches!(change.action, Action::Edit(_)) && player.preparing() && !player.keeps_edits() {
            return Err(busy("Blue is preparing audio. Try again."));
        }
        // Play and Render also settle editor fields. Neither may request or
        // consume consent to clear history on the user's behalf.
        if editor.pending(cx) || self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            return Err(busy(
                "An editor in Blue has changes that are not applied. Apply or discard them and try again.",
            ));
        }
        Ok(())
    }

    /// Carry out a call that is allowed and has passed `control_check`.
    pub(crate) fn control_change(
        &mut self,
        request: ChangeRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let change = request.query();
        match &change.action {
            Action::Edit(edit) => {
                let result = self.control_edit(edit, window, cx);
                request.respond(result);
            }
            Action::Stop => {
                let result = self.control_stop(cx);
                request.respond(result);
            }
            Action::Play => self.control_play(request, window, cx),
            Action::Render { filename, choose } => {
                let (filename, choose) = (filename.clone(), *choose);
                self.control_render(request, filename, choose, window, cx);
            }
        }
    }

    fn control_edit(
        &mut self,
        edit: &Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, Failure> {
        let applied = {
            let editor = self.control_editor()?.read(cx);
            let history = editor.history().ok_or_else(inspect::no_project)?;
            edit::apply(history.document(), edit)?
        };
        self.control_publish(applied, window, cx)
    }

    /// Publish a tool's edit of the current document as one undo step.
    pub(crate) fn control_publish(
        &mut self,
        applied: edit::Applied,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, Failure> {
        if applied.inverse.is_empty() {
            return Ok(edit::written(self.control_receipt(cx)?, false, &[]));
        }
        let project = self.control_editor()?.clone();
        let sources = |editor: &ProjectEditor| {
            editor.history().map(|history| {
                (
                    ScriptKind::ALL.map(|kind| history.document().script_source(kind)),
                    history.document().clojure_dependencies_source(),
                )
            })
        };
        let before = sources(project.read(cx));
        self.tool_notice = None;
        if !self.run_prepared_project_command(
            Command::Tool(Box::new(applied)),
            EditOwner::Project,
            window,
            cx,
        ) {
            return Err(busy("Blue could not apply the edit. Try again."));
        }
        let keys = self.control_project_keys(cx);
        permission::note_edit(keys, cx);
        // A new or changed script or Clojure dependency list needs permission again.
        let after = sources(project.read(cx));
        for kind in ScriptKind::ALL {
            let source = |all: &Option<([Vec<u8>; 3], Vec<u8>)>| {
                all.as_ref()
                    .map(|(scripts, _)| scripts[kind as usize].clone())
            };
            if source(&before) != source(&after) {
                crate::script_permission::cancel(&project, cx);
                crate::script_permission::withdraw(&project, kind, cx);
            }
        }
        if before.as_ref().map(|(_, deps)| deps.as_slice())
            != after.as_ref().map(|(_, deps)| deps.as_slice())
        {
            crate::script_permission::cancel(&project, cx);
            crate::script_permission::withdraw(
                &project,
                crate::script_permission::store::PermissionKind::ClojureLibraries,
                cx,
            );
        }
        let warnings: Vec<_> = self
            .tool_notice
            .take()
            .map(str::to_owned)
            .into_iter()
            .collect();
        Ok(edit::written(self.control_receipt(cx)?, true, &warnings))
    }

    fn control_stop(&mut self, cx: &mut Context<Self>) -> Result<Value, Failure> {
        let receipt = self.control_receipt(cx)?;
        // Stop also ends an action that waits for permission to run scripts.
        self.cancel_script_prompt(cx);
        let status = if self.sounding(cx) {
            self.stop_transport(cx);
            "stopped"
        } else {
            "already_stopped"
        };
        Ok(json!({"receipt": receipt, "status": status, "playing": false}))
    }

    /// Whether anything plays or is about to. Project Audio that only waits
    /// for Clips does not.
    fn sounding(&self, cx: &App) -> bool {
        let player = self.player.read(cx);
        let parked = player.clips_status().is_some_and(|status| {
            status.powered
                && !status.audition_active
                && status
                    .state
                    .as_ref()
                    .is_some_and(|state| state.transport == ScheduledTransport::Parked)
        });
        player.active() && (!parked || player.transport_pending() || player.preparing())
    }

    /// The toolbar's Play. It answers once the engine plays or has refused.
    fn control_play(
        &mut self,
        request: ChangeRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (receipt, project) = match (self.control_receipt(cx), self.control_editor()) {
            (Ok(receipt), Ok(project)) => (receipt, project.clone()),
            (Err(failure), _) | (_, Err(failure)) => return request.respond(Err(failure)),
        };
        if self.offline.is_some() {
            return request.respond(Err(busy("A render is running.")));
        }
        if project.read(cx).transport().is_none() {
            return request.respond(Err(engine_unavailable()));
        }
        if self.player.read(cx).preparing() {
            return request.respond(Err(busy("Blue is already preparing to play.")));
        }
        if let Some((run, _)) = self.joinable_run(cx) {
            if self.join_blocked(cx) {
                return request.respond(Err(busy(
                    "An editor in Blue has changes that are not applied. Apply or discard them and try again.",
                )));
            }
            if self.restarts_audio(cx) {
                if !self.settle_timeline_edits(window, cx) {
                    return request.respond(Err(busy(
                        "An editor in Blue has changes that cannot be applied.",
                    )));
                }
                if !permitted_unattended(&project, play_needs, cx) {
                    return request.respond(Err(scripts_not_allowed()));
                }
            }
            let receipt = self.control_receipt(cx).unwrap_or(receipt);
            let revoked = permission::revoked(Permission::Playback, cx);
            let reply: Reply = Arc::new(Mutex::new(Some(request)));
            let recall = Recall::new(gate(&reply, &revoked));
            match self.join_score(run, Some(recall.clone()), cx) {
                Ok((run, join)) => {
                    let join = Join {
                        run,
                        request: join,
                        recall,
                        revoked,
                    };
                    self.control_await_join(reply, receipt, join, cx);
                }
                Err(reason) => answer(&reply, Err(Failure::new("ENGINE_UNAVAILABLE", reason))),
            }
            return;
        }
        let player = self.player.read(cx);
        if player.active() {
            // An audition or a Test is not the Score.
            let score = match player.clips_status() {
                Some(status) => {
                    !status.audition_active
                        && (status.state.as_ref()).is_some_and(|state| state.score_participating)
                }
                None => player.score_token().is_some(),
            };
            return request.respond(if score {
                Ok(started(receipt, "already_playing"))
            } else {
                Err(busy("Another engine playback session is currently active."))
            });
        }
        if !self.settle_timeline_edits(window, cx) {
            return request.respond(Err(busy(
                "An editor in Blue has changes that cannot be applied.",
            )));
        }
        // Nobody answers for the client, so scripts run only if allowed.
        if !permitted_unattended(&project, play_needs, cx) {
            return request.respond(Err(scripts_not_allowed()));
        }
        // Applying a draft above moves the receipt.
        let receipt = self.control_receipt(cx).unwrap_or(receipt);
        let revoked = permission::revoked(Permission::Playback, cx);
        self.play_or_join(window, cx);
        let Some(token) = self.player.read(cx).score_token() else {
            return request.respond(Err(engine_unavailable()));
        };
        let reply: Reply = Arc::new(Mutex::new(Some(request)));
        self.control_await_score(reply, receipt, token, revoked, cx);
    }

    /// Answer a Play once the Score preparation of `token` sounds or fails.
    fn control_await_score(
        &mut self,
        reply: Reply,
        receipt: Value,
        token: Arc<AtomicBool>,
        revoked: Arc<AtomicBool>,
        cx: &mut Context<Self>,
    ) {
        let gate = gate(&reply, &revoked);
        self.player.update(cx, |player, _| {
            // A new pass may have replaced the fallback before this poll.
            if player.runs_score(&token) {
                player.gate_score(gate.clone());
            }
        });
        let player = self.player.clone();
        cx.spawn(async move |_, cx| {
            loop {
                let outcome = cx.update(|cx| {
                    let state = player.read(cx);
                    let runs = state.runs_score(&token);
                    if runs && !state.preparing() && state.elapsed().is_some() {
                        return Some(Ok(()));
                    }
                    if !gate() {
                        if runs {
                            player.update(cx, |player, cx| {
                                player.stop();
                                cx.notify();
                            });
                        }
                        return Some(Err(gave_up(&revoked)));
                    }
                    if let Some(reason) = state.score_failure(&token) {
                        return Some(Err(Failure::new("ENGINE_UNAVAILABLE", reason)));
                    }
                    (!runs || !state.active()).then(|| {
                        Err(Failure::new(
                            "ENGINE_UNAVAILABLE",
                            "Playback was stopped before it started.",
                        ))
                    })
                });
                if let Some(outcome) = outcome {
                    return answer(&reply, outcome.map(|()| started(receipt, "started")));
                }
                cx.background_executor().timer(PLAYBACK_POLL).await;
            }
        })
        .detach();
    }

    /// Answer a join with what the Clips engine did about it. Once the engine
    /// has the join it cannot be cancelled, and the answer says what it did.
    fn control_await_join(
        &mut self,
        reply: Reply,
        receipt: Value,
        join: Join,
        cx: &mut Context<Self>,
    ) {
        let player = self.player.clone();
        let transport = player.read(cx).transport_epoch();
        let gate = gate(&reply, &join.revoked);
        cx.spawn(async move |shell, cx| {
            loop {
                let refused = |reason: Option<String>| {
                    Err(reason.map_or_else(engine_unavailable, |reason| {
                        Failure::new("ENGINE_UNAVAILABLE", reason)
                    }))
                };
                let outcome = cx.update(|cx| {
                    if !gate() && (join.recall.recall() || reply.is_poisoned()) {
                        return Some(Err(gave_up(&join.revoked)));
                    }
                    let state = player.read(cx);
                    // The Score could not share, so an ordinary pass plays it.
                    if join.recall.matches_fallback(join.run, join.request)
                        && let Some(token) = state.replaced_by(join.run)
                    {
                        return Some(Ok(Some(token)));
                    }
                    if state.score_refusal_pending_for(join.run, join.request) {
                        return None;
                    }
                    let Some(status) = state.clips_status().filter(|s| s.run == join.run) else {
                        // A session that failed, as a recompile can, says why.
                        let why = state
                            .failure()
                            .filter(|_| state.failed && state.transport_epoch() == transport);
                        return Some(refused(why.map(str::to_owned)));
                    };
                    let result = status.results.iter().find(|r| r.request == join.request)?;
                    match result.code {
                        ClipResultCode::Reserved | ClipResultCode::Ready => None,
                        ClipResultCode::Applied => Some(Ok(None)),
                        _ => Some(refused(result.message.clone())),
                    }
                });
                match outcome {
                    Some(Ok(Some(token))) => {
                        let _ = shell.update(cx, |shell, cx| {
                            shell.control_await_score(reply, receipt, token, join.revoked, cx);
                        });
                        return;
                    }
                    Some(outcome) => {
                        return answer(&reply, outcome.map(|_| started(receipt, "started")));
                    }
                    None => {}
                }
                cx.background_executor().timer(PLAYBACK_POLL).await;
            }
        })
        .detach();
    }

    /// The normal Render to Disk job into a plain new WAV file, without any
    /// command that follows a render.
    fn control_render(
        &mut self,
        request: ChangeRequest,
        filename: String,
        choose: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The picker owns the request exclusively until dispatch. A late
        // selection must pass admission again without consulting shared state.
        let revoked = permission::revoked(Permission::Render, cx);
        let folder = match self.control_render_folder(choose, cx) {
            Ok(folder) => folder,
            Err(failure) => return request.respond(Err(failure)),
        };
        if let Some(folder) = folder {
            return self.control_start_render(request, revoked, folder.join(filename), window, cx);
        }
        let Ok(project) = self.control_editor().cloned() else {
            return request.respond(Err(inspect::no_project()));
        };
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return request.respond(Err(busy("Blue is busy. Try again.")));
        };
        self.picking = true;
        cx.notify();
        let project_folder = project
            .read(cx)
            .directory()
            .map(std::path::Path::to_path_buf);
        let selection = crate::file_dialog::open_paths(
            crate::file_dialog::specs::MCP_RENDER_FOLDER
                .request()
                .project_folder(project_folder),
            window,
            cx,
        );
        cx.spawn_in(window, async move |shell, cx| {
            let folder = selection
                .await
                .ok()
                .flatten()
                .and_then(|paths| paths.into_iter().next());
            let _ = cx.update(|window, cx| {
                let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
                let _ = shell.update(cx, |shell, cx| {
                    shell.picking = false;
                    cx.notify();
                    let Some(folder) = folder else {
                        return request.respond(Err(Failure::new(
                            "CANCELLED",
                            "Destination folder selection was cancelled.",
                        )));
                    };
                    // Choosing took a while, so check everything again.
                    let check = {
                        if request.cancelled() {
                            return;
                        }
                        let change = request.query();
                        if revoked.load(Ordering::Acquire) {
                            Err(gave_up(&revoked))
                        } else if !current {
                            Err(Failure::new(
                                "CONFLICT",
                                "The project changed while choosing a folder.",
                            ))
                        } else {
                            shell
                                .control_check(change, window, cx)
                                .and_then(|()| shell.control_render_folder(true, cx))
                        }
                    };
                    match check {
                        Ok(_) => {
                            shell.control_start_render(
                                request,
                                revoked,
                                folder.join(filename),
                                window,
                                cx,
                            );
                        }
                        Err(failure) => request.respond(Err(failure)),
                    }
                });
            });
        })
        .detach();
    }

    /// Whether a render may start, and the project folder unless the user is
    /// to choose one.
    fn control_render_folder(&self, choose: bool, cx: &App) -> Result<Option<PathBuf>, Failure> {
        let editor = self.control_editor()?.read(cx);
        if self.offline.is_some() || editor.transport().is_none() {
            return Err(busy("Blue cannot start a render now."));
        }
        let properties = editor
            .project_properties()
            .ok_or_else(inspect::no_project)?;
        if properties.disk_complete_override {
            return Err(Failure::new(
                "UNSUPPORTED_CONTENT",
                "The project's complete disk command names its own output file, which MCP cannot replace.",
            ));
        }
        if !properties.disk_advanced.trim().is_empty() {
            return Err(Failure::new(
                "UNSUPPORTED_CONTENT",
                "MCP render refuses projects with non-empty diskAdvancedSettings.",
            ));
        }
        if choose {
            return Ok(None);
        }
        // An unsaved import has a media folder, never a place for output.
        editor
            .path()
            .is_some()
            .then(|| editor.save_directory())
            .flatten()
            .map(|folder| Some(folder.to_owned()))
            .ok_or_else(|| {
                Failure::new(
                    "OUTPUT_REJECTED",
                    "Unsaved project has no project folder. Save the project or choose destination \"choose\".",
                )
            })
    }

    fn control_start_render(
        &mut self,
        request: ChangeRequest,
        revoked: Arc<AtomicBool>,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if request.cancelled() {
            return;
        }
        if revoked.load(Ordering::Acquire) {
            return request.respond(Err(gave_up(&revoked)));
        }
        let prepared = (|| {
            let project = self.control_editor()?.clone();
            if project.read(cx).pending(cx)
                || self.competing_project_draft(cx)
                || self.timeline_renaming(cx)
                || !self.settle_timeline_edits(window, cx)
            {
                return Err(busy(
                    "An editor in Blue has changes that are not applied. Apply or discard them and try again.",
                ));
            }
            // Nobody answers for the client, so scripts run only if allowed.
            if !permitted_unattended(&project, |document| document.render_script_needs(true), cx) {
                return Err(scripts_not_allowed());
            }
            let receipt = self.control_receipt(cx)?;
            let editor = project.read(cx);
            let properties = editor
                .project_properties()
                .ok_or_else(inspect::no_project)?;
            let rejected = |error: String| Failure::new("OUTPUT_REJECTED", error);
            if let Some(source) = editor.source_directory() {
                source
                    .save_changes_base(&path)
                    .map_err(|error| rejected(error.to_string()))?;
            }
            let disk = crate::settings::current(cx).disk_output;
            let target = offline::Export::Wave
                .target(path.clone(), &disk, &properties)
                .map_err(rejected)?;
            Ok((receipt, target))
        })();
        let (receipt, target) = match prepared {
            Ok(prepared) => prepared,
            Err(failure) => return request.respond(Err(failure)),
        };
        let reply: Reply = Arc::new(Mutex::new(Some(request)));
        let gate = gate(&reply, &revoked);
        if !gate() {
            return answer(&reply, Err(gave_up(&revoked)));
        }
        let report: offline::Report = {
            let reply = reply.clone();
            let revoked = revoked.clone();
            Box::new(move |result, cancelled| {
                answer(
                    &reply,
                    match result {
                        Ok(path) => Ok(json!({
                            "outputPath": path.to_string_lossy(),
                            "receipt": receipt,
                        })),
                        Err(_) if revoked.load(Ordering::Acquire) => Err(gave_up(&revoked)),
                        Err(_) if cancelled => {
                            Err(Failure::new("CANCELLED", "The render was cancelled."))
                        }
                        Err(error) => Err(Failure::new(render_failure(error), error)),
                    },
                );
            })
        };
        // The Program Settings command follows only the user's own renders.
        let caller = offline::Caller { report, gate };
        self.start_offline(target, String::new(), Some(caller), window, cx);
        let Some(job) = self.offline.clone() else {
            return answer(&reply, Err(busy("Blue could not start the render.")));
        };
        // Stop the engine as soon as the render may no longer go on.
        cx.spawn(async move |_, cx| {
            loop {
                if !watch_render_reply(
                    reply_state(&reply, &revoked, ChangeRequest::cancelled),
                    || job.cancel(),
                    || answer(&reply, Err(gave_up(&revoked))),
                ) {
                    break;
                }
                cx.background_executor().timer(PLAYBACK_POLL).await;
            }
        })
        .detach();
    }
}

/// Electron's code for a render that failed.
fn render_failure(error: &str) -> &'static str {
    if error.starts_with(offline::COMPILE_FAILED) {
        "UNSUPPORTED_CONTENT"
    } else if error.starts_with(offline::NO_ENGINE) {
        "ENGINE_UNAVAILABLE"
    } else {
        "OUTPUT_REJECTED"
    }
}

#[cfg(test)]
mod tests {
    use super::{ReplyState, offline, render_failure, reply_state, resolve, watch_render_reply};
    use crate::engine::Player;
    use std::sync::{Mutex, atomic::AtomicBool};

    #[test]
    fn poisoned_reply_cancels_work_and_only_reports_failure_once() {
        let slot = Mutex::new(Some(17));
        let revoked = AtomicBool::new(false);
        assert!(
            std::panic::catch_unwind(|| {
                let _guard = slot.lock().unwrap();
                panic!("fault while holding MCP reply");
            })
            .is_err()
        );
        let mut cancelled = false;
        let mut answers = 0;
        assert!(!watch_render_reply(
            reply_state(&slot, &revoked, |_| panic!("consulted poisoned request")),
            || cancelled = true,
            || resolve(&slot, Err(super::gave_up(&revoked)), |id, result| {
                assert!(matches!(
                    slot.try_lock(),
                    Err(std::sync::TryLockError::Poisoned(_))
                ));
                assert_eq!(id, 17);
                assert_eq!(result.unwrap_err().code, "CANCELLED");
                answers += 1;
            }),
        ));
        assert!(cancelled);
        assert_eq!(answers, 1);
        resolve(&slot, Ok(serde_json::Value::Null), |_, _| {
            panic!("late worker answered twice")
        });
    }

    #[test]
    fn score_failure_belongs_only_to_the_failed_pass_even_after_refusal() {
        let mut player = Player::default();
        let first = player.prepare_score();
        assert!(player.refuse_preparation(&first, "original refusal"));
        assert!(!player.runs_score(&first));
        assert_eq!(player.score_failure(&first), Some("original refusal"));
        let next = player.prepare_score();
        assert_eq!(player.score_failure(&first), None);
        assert!(player.finish_preparation(&next, &Err::<(), _>("replacement failure".into())));
        assert_eq!(player.score_failure(&first), None);
        assert_eq!(player.score_failure(&next), Some("replacement failure"));
    }

    #[test]
    fn healthy_reply_is_taken_before_delivery_and_not_cancelled_after_success() {
        let slot = Mutex::new(Some(23));
        let revoked = AtomicBool::new(false);
        assert_eq!(reply_state(&slot, &revoked, |_| false), ReplyState::Waiting);
        assert_eq!(reply_state(&slot, &revoked, |_| true), ReplyState::Cancel);
        let mut cancelled = false;
        assert!(!watch_render_reply(
            reply_state(&slot, &AtomicBool::new(true), |_| false),
            || cancelled = true,
            || panic!("revocation preempted the worker's publication result"),
        ));
        assert!(cancelled);
        let mut answered = false;
        resolve(&slot, Ok(serde_json::json!(23)), |id, result| {
            assert!(slot.try_lock().unwrap().is_none());
            assert_eq!(result.unwrap(), id);
            answered = true;
            resolve(&slot, Ok(serde_json::Value::Null), |_, _| {
                panic!("second answer")
            });
        });
        assert!(answered);
        assert_eq!(
            reply_state(&slot, &revoked, |_| false),
            ReplyState::Answered
        );
    }

    #[test]
    fn a_failed_render_has_electrons_code() {
        for (start, code) in [
            (offline::COMPILE_FAILED, "UNSUPPORTED_CONTENT"),
            (offline::NO_ENGINE, "ENGINE_UNAVAILABLE"),
            ("The destination already exists.", "OUTPUT_REJECTED"),
        ] {
            assert_eq!(render_failure(&format!("{start} x")), code);
        }
    }
}
