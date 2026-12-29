//! Audition owns a detached score and one Player request. An idle powered
//! launcher can yield its device with consent and worker confirmation.
use super::{Playback, Workbench, sound_object_editor::track_clip::Scope as ClipPreview};
use crate::{
    engine::{LauncherCommand, LauncherStatus},
    project::{PlaybackScope, ProjectEditor},
};
use blue_data::project::{ProjectDocument, ScheduledScore};
use gpui_kit::{App, Context, Entity, PromptLevel, Window, component::WindowExt};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::TryRecvError,
    },
    time::Duration,
};

const AUDIO_BUSY: &str = "Stop playback and release live input before auditioning.";

struct Audition {
    project: Entity<ProjectEditor>,
    scope: PlaybackScope,
    epoch: u64,
    targets: Vec<String>,
    preview: Option<ClipPreview>,
    requires_clean_drafts: bool,
    mode_owned: bool,
}

impl Audition {
    fn project_current(&self, shell: &Workbench, window: &Window, cx: &Context<Workbench>) -> bool {
        Workbench::owns_window(window, cx)
            && matches!(&shell.playback, Playback::Project(current) if current == &self.project)
            && (self.project.read(cx).playback_scope())
                .is_some_and(|scope| scope.same_project(&self.scope))
    }

    fn current(&self, shell: &Workbench, window: &mut Window, cx: &mut Context<Workbench>) -> bool {
        self.project_current(shell, window, cx)
            && self.project.read(cx).editor_revision() == self.epoch
            && shell.offline.is_none()
            && !window.has_active_dialog(cx)
            && self
                .preview
                .as_ref()
                .is_none_or(|p| shell.clip_preview_current(p, window, cx))
            && (!self.requires_clean_drafts
                || (!shell.competing_project_draft(cx) && !shell.timeline_renaming(cx)))
            && !self.project.read(cx).pending(cx)
            && !self.project.read(cx).prompt_active()
            && targets_for(self.project.read(cx)) == self.targets
    }

    /// Whether an accepted request still stands. An edit made while it is
    /// prepared does not end it.
    fn wanted(&self, shell: &Workbench, window: &mut Window, cx: &mut Context<Workbench>) -> bool {
        if self.project.read(cx).editor_revision() == self.epoch {
            return self.current(shell, window, cx);
        }
        self.project_current(shell, window, cx)
            && shell.offline.is_none()
            && !window.has_active_dialog(cx)
            && !self.project.read(cx).pending(cx)
            && !self.project.read(cx).prompt_active()
            && targets_for(self.project.read(cx)) == self.targets
    }
}

fn targets_for(project: &crate::project::ProjectEditor) -> Vec<String> {
    // A pending clip audition must lose authority even if the same clip
    // stays first when a range replaces the single selection.
    if project.score_selection().len() > 1 {
        return project.score_selection().to_vec();
    }
    if let Some(id) = project.selected_track_clip() {
        return vec![id.to_owned()];
    }
    match project.inspected_object() {
        Some(key) => vec![key.to_opaque_id()],
        None => project.score_selection().to_vec(),
    }
}

fn shared_audition_score(
    document: &ProjectDocument,
    targets: &[String],
    is_clip: bool,
    status: &LauncherStatus,
) -> Option<ScheduledScore> {
    if !status.supports_shared_audition
        || is_clip
        || document.document_id() != status.document
        || document.revision() != status.revision
    {
        return None;
    }
    let state = status.state.as_ref()?;
    let audition_doc = document.clone().into_audition_snapshot(targets).ok()?;
    let score = audition_doc.prepare_scheduled_score().ok()?;
    if score.end_beat <= score.start_beat
        || score.events.is_empty()
        || score.events.iter().any(|event| {
            event.start_beat < score.start_beat
                || event.start_beat >= score.end_beat
                || event.end_beat > score.end_beat
        })
    {
        return None;
    }
    let (rate, quantum) = crate::engine::parse_csd_layout(&score.startup.csd_text)?;
    if rate != state.sample_rate || quantum != state.ksmps {
        return None;
    }
    let all_instruments_loaded = score.events.iter().all(|event| {
        event.pfields.first().is_some_and(|&p1| {
            p1 > 0.
                && p1.fract() == 0.
                && p1 <= f64::from(u32::MAX)
                && status.startup_instruments.contains(&(p1 as u32))
        })
    });
    all_instruments_loaded.then_some(score)
}

impl Workbench {
    pub(super) fn can_audition(&self, cx: &App) -> bool {
        let Playback::Project(editor) = &self.playback else {
            return false;
        };
        let editor = editor.read(cx);
        self.offline.is_none()
            && editor.inspected_source_row().is_none()
            && !editor.multi_selection_with_clips()
            && (editor.inspected_object().is_some()
                || editor
                    .selected_track_clip_document()
                    .is_some_and(|(target, doc)| {
                        editor.track_audio_root().is_some()
                            && doc.audio_clip_path(target).is_some_and(|path| {
                                !path.is_empty()
                                    && !matches!(
                                        editor.waveform(path),
                                        Some(crate::project::WaveformPreview::Missing)
                                    )
                            })
                    })
                || (editor.selected_track_clip().is_none() && !editor.score_selection().is_empty()))
            && editor.transport().is_some()
    }

    fn clip_preview_current(
        &self,
        preview: &ClipPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.score_panel() else {
            return false;
        };
        self.in_panel_window(panel.id, window, cx, |window, cx| {
            self.score_panel_in(window, cx)
                && !window.has_active_dialog(cx)
                && panel
                    .sound_object
                    .read(cx)
                    .track_scope_current(preview, window, cx)
        }) == Some(true)
    }

    pub(super) fn audition_score_from_clip(
        &mut self,
        preview: ClipPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::owns_window(window, cx) {
            self.begin_audition(Some(preview), window, cx);
            return;
        }
        let main = self.main_window;
        let owner = cx.weak_entity();
        cx.defer(move |cx| {
            super::frames::with_main(&owner, main, cx, |workbench, window, cx| {
                workbench.begin_audition(Some(preview), window, cx);
            });
        });
    }

    pub(super) fn audition_score(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.begin_audition(None, window, cx);
    }

    fn begin_audition(
        &mut self,
        preview: Option<ClipPreview>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if preview
            .as_ref()
            .is_some_and(|p| !self.clip_preview_current(p, window, cx))
        {
            return;
        }
        if !Self::owns_window(window, cx) || window.has_active_dialog(cx) || !self.can_audition(cx)
        {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        if self.player.read(cx).audition_handoff_active() {
            return;
        }
        let project = project.clone();
        let shared_status = self.player.read(cx).clips_status().cloned();
        let shared = shared_status.is_some();
        let replacing_audition = shared_status
            .as_ref()
            .is_some_and(|status| status.audition_active);
        if shared && !replacing_audition && self.audition_yield_fence(cx).is_none() {
            super::files::alert(AUDIO_BUSY, window, cx);
            return;
        }
        let targets = targets_for(project.read(cx));
        let is_clip = project.read(cx).selected_track_clip().is_some();
        if shared || is_clip {
            if project.read(cx).pending(cx)
                || self.competing_project_draft(cx)
                || self.timeline_renaming(cx)
            {
                super::files::alert(
                    if is_clip {
                        "Apply or discard pending edits before previewing the AudioClip."
                    } else {
                        "Apply or discard pending edits before auditioning with Project Audio."
                    },
                    window,
                    cx,
                );
                return;
            }
        } else {
            if !self.settle_timeline_edits(window, cx) || !self.can_audition(cx) {
                return;
            }
            if project.read(cx).pending(cx)
                && !self.apply_project_command(super::Command::Apply, window, cx)
            {
                return;
            }
        }
        let editor = project.read(cx);
        let epoch = editor.editor_revision();
        if editor.prompt_active() || editor.pending(cx) || targets_for(editor) != targets {
            return;
        }
        let Some(scope) = editor.playback_scope() else {
            return;
        };
        let request = Audition {
            project,
            scope,
            epoch,
            targets,
            preview,
            requires_clean_drafts: shared || is_clip,
            mode_owned: shared_status
                .as_ref()
                .is_some_and(|s| s.mode_hold.get().is_some()),
        };
        if !shared {
            if self.permit_audition(&request, window, cx) {
                self.start_audition(request, None, window, cx);
            }
            return;
        }
        // Check eligibility using already-read document and LauncherStatus
        // before mutating entities to avoid re-entrant GPUI borrows.
        // Project Audio still has the instruments of an older project.
        let eligible = shared_status.as_ref().filter(|_| !self.out_of_date(cx));
        #[cfg(test)]
        let eligible = eligible.filter(|_| !self.player.read(cx).test_without_shared_audition);
        if let Some(status) = eligible {
            let document = request
                .project
                .read(cx)
                .history()
                .map(|history| history.document().clone());
            if let Some(document) = document
                && let Some(score) =
                    shared_audition_score(&document, &request.targets, is_clip, status)
            {
                let run = status.run;
                let outcome = self.player.update(cx, |player, cx| {
                    let result = player.command_clips_for(
                        &document,
                        run,
                        LauncherCommand::Audition(Box::new(score)),
                    );
                    cx.notify();
                    result
                });
                if let Err(error) = outcome {
                    super::files::alert(&error, window, cx);
                }
                return;
            }
        }
        if replacing_audition {
            super::files::alert(AUDIO_BUSY, window, cx);
            return;
        }
        let Some(fence) = self.audition_yield_fence(cx) else {
            super::files::alert(AUDIO_BUSY, window, cx);
            return;
        };
        if !self.permit_audition(&request, window, cx) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Render selection separately?",
            Some("Temporarily close project audio to render the selection?"),
            &["Cancel", "Render separately"],
            cx,
        );
        let answer = crate::file_dialog::panel_question(answer, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            if matches!(answer.await, Ok(1)) {
                let _ = cx.update(|window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.yield_for_audition(request, fence, window, cx);
                    });
                });
            }
        })
        .detach();
    }

    fn permit_audition(
        &mut self,
        request: &Audition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let targets = request.targets.clone();
        let preview = request.preview.clone();
        self.permit_scripts(
            move |document| {
                document
                    .clone()
                    .into_audition_snapshot(&targets)
                    .map_or_else(
                        |_| document.stored_scripts(),
                        |audition| audition.render_script_needs(false),
                    )
            },
            window,
            cx,
            |shell, window, cx| {
                // An audition replaces an ordinary pass, which allowing must
                // never do. Project Audio asks before it is closed.
                let player = shell.player.read(cx);
                if !player.active() || player.clips_status().is_some() {
                    shell.begin_audition(preview, window, cx);
                }
            },
        )
    }

    pub(super) fn audition_yield_fence(&self, cx: &App) -> Option<(u64, u64)> {
        // The engine cannot see a manual trigger until its batch is ready.
        if self.blue_live.as_ref().is_some_and(|view| {
            let live = view.read(cx);
            live.repeat_active() || live.preparing()
        }) {
            return None;
        }
        self.player.read(cx).audition_yield_fence()
    }

    fn yield_for_audition(
        &mut self,
        request: Audition,
        fence: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !request.wanted(self, window, cx) || self.audition_yield_fence(cx) != Some(fence) {
            return;
        }
        let (token, reply) = match self.player.update(cx, |player, cx| {
            let request = player.request_audition_yield(fence)?;
            cx.notify();
            Ok::<_, String>(request)
        }) {
            Ok(request) => request,
            Err(error) => {
                super::files::alert(&error, window, cx);
                return;
            }
        };
        cx.spawn_in(window, async move |shell, cx| {
            let accepted = loop {
                if token.load(Ordering::Acquire) {
                    return;
                }
                match reply.try_recv() {
                    Ok(accepted) => break accepted,
                    Err(TryRecvError::Disconnected) => break false,
                    Err(TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(25))
                            .await
                    }
                }
            };
            let _ = cx.update(|window, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    let current = shell.player.update(cx, |player, cx| {
                        let current = player.finish_audition_yield(&token, accepted);
                        if current {
                            cx.notify();
                        }
                        current
                    });
                    if !current {
                        return;
                    }
                    if accepted {
                        shell.start_audition(request, Some(token), window, cx);
                    } else if request.wanted(shell, window, cx) {
                        super::files::alert(AUDIO_BUSY, window, cx);
                    }
                });
            });
        })
        .detach();
    }

    fn start_audition(
        &mut self,
        request: Audition,
        yielded: Option<Arc<AtomicBool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let snapshot = request
            .wanted(self, window, cx)
            .then(|| request.project.read(cx).disk_snapshot())
            .flatten();
        let Some((mut host, document)) = snapshot else {
            if let Some(token) = yielded {
                self.player.update(cx, |player, cx| {
                    player.finish_preparation(&token, &Ok(()));
                    cx.notify();
                });
                self.restore_audition_audio(&request, &token, window, cx);
            }
            return;
        };
        let restore = yielded.is_some();
        let token = yielded.unwrap_or_else(|| {
            self.player.update(cx, |player, cx| {
                cx.notify();
                player.prepare()
            })
        });
        let jobs = self.player.read(cx).generation.clone();
        let selection = request.targets.clone();
        let needs = document
            .clone()
            .into_audition_snapshot(&selection)
            .map_or_else(
                |_| document.stored_scripts(),
                |audition| audition.render_script_needs(false),
            );
        let pending_runs = crate::script_permission::runs_flags(&needs, &host);
        self.player
            .update(cx, |player, _| player.note_pending_runs(pending_runs));
        let revocations = request.project.read(cx).revocations();
        host.cancelled = token.clone();
        let worker = cx.background_executor().spawn(async move {
            let doc = document.into_audition_snapshot(&selection)?;
            let _guard = jobs.lock().map_err(|_| "Audition interrupted.")?;
            if host.cancelled.load(Ordering::Acquire) {
                return Err("Audition cancelled.".to_owned());
            }
            let (plan, _) = blue_host::compile_playback_observed(
                &doc,
                &host,
                blue_data::project::CsdOptions {
                    emit_metering: false,
                },
            );
            let plan = plan.map_err(crate::script_permission::app_wording);
            let transport = doc.transport().ok_or("Audition timing is unavailable.")?;
            plan.map(|plan| (Arc::new(plan), transport))
        });
        cx.spawn_in(window, async move |shell, cx| {
            let result = worker.await;
            let _ = cx.update(|window, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    let now = request.project.read(cx).revocations();
                    let revoked = crate::script_permission::revoked(&needs, revocations, now);
                    let valid = !token.load(Ordering::Acquire) && request.wanted(shell, window, cx);
                    shell.player.update(cx, |player, cx| {
                        if revoked {
                            let reason = crate::script_permission::REVOKED;
                            if player.refuse_preparation(&token, reason) {
                                cx.notify();
                            }
                            return;
                        }
                        if !valid {
                            let current = if restore {
                                player.finish_preparation(&token, &Ok(()))
                            } else {
                                player.cancel_preparation(&token)
                            };
                            if current {
                                cx.notify();
                            }
                        } else if player.finish_preparation(&token, &result) {
                            if let Ok((plan, transport)) = result {
                                player.start_audition(
                                    plan,
                                    transport,
                                    request.targets.clone(),
                                    request.scope.directory(),
                                    cx,
                                );
                            }
                            cx.notify();
                        }
                    });
                });
            });
            if restore {
                loop {
                    let waiting = cx
                        .update(|window, cx| {
                            shell
                                .update(cx, |shell, cx| {
                                    let player = shell.player.read(cx);
                                    if !player.owns_audition_restore(&token) {
                                        return false;
                                    }
                                    if player.active() {
                                        return true;
                                    }
                                    shell.restore_audition_audio(&request, &token, window, cx);
                                    false
                                })
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if !waiting {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(40))
                        .await;
                }
            }
        })
        .detach();
    }

    fn restore_audition_audio(
        &mut self,
        request: &Audition,
        token: &Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let restore = self.player.update(cx, |player, cx| {
            let taken = player.take_audition_restore(token);
            if taken {
                // The handoff has ended even if Project Audio cannot restart.
                cx.notify();
            }
            taken
        });
        if !restore
            || !request.project_current(self, window, cx)
            || self.offline.is_some()
            || (request.mode_owned
                && crate::settings::audio_mode(cx) != crate::settings::AudioMode::AlwaysOn)
        {
            return;
        }
        let Some(history) = request.project.read(cx).history() else {
            return;
        };
        let document = history.document().clone();
        let project = request.project.read(cx);
        let host = project.host_options().unwrap_or_default();
        let jar = project.launch_jar().map(std::path::Path::to_owned);
        let directory = project.directory().map(std::path::Path::to_owned);
        let outcome = self.player.update(cx, |player, cx| {
            let diagnostic = player.failed.then(|| player.messages().to_string());
            // Where the project is now, which Save As may have changed.
            if request.mode_owned {
                player.start_mode_audio(
                    document,
                    directory.as_deref(),
                    host,
                    jar.as_deref(),
                    cx,
                )?;
            } else {
                player.start_clips(
                    document,
                    directory.as_deref(),
                    host,
                    jar.as_deref(),
                    LauncherCommand::Power,
                    cx,
                )?;
            }
            if let Some(diagnostic) = diagnostic {
                player.report_input(diagnostic, cx);
            }
            Ok::<_, String>(())
        });
        if let Err(error) = outcome {
            super::files::alert(&error, window, cx);
        }
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    use crate::project::Target;
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn pending_clip_request_expires_when_range_keeps_the_same_first_clip(cx: &mut TestAppContext) {
        let xml = include_str!("../../../../rust/fixtures/mixer-track-audio-interleaved.blue");
        let (_dir, shell, mut view) = crate::test_support::open_score(cx, xml, true);
        view.update(|window, cx| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                unreachable!()
            };
            let project = project.clone();
            let clips = &project
                .read(cx)
                .history()
                .unwrap()
                .document()
                .keyed_score_timeline()[0]
                .layers[0]
                .clips;
            let ids = clips
                .iter()
                .map(|c| c.key.to_opaque_id())
                .collect::<Vec<_>>();
            project.update(cx, |p, cx| {
                p.accept_selection(&Target::TrackClip(ids[0].clone()), window, cx)
            });
            let request = Audition {
                scope: project.read(cx).playback_scope().unwrap(),
                epoch: project.read(cx).editor_revision(),
                targets: targets_for(project.read(cx)),
                preview: None,
                requires_clean_drafts: false,
                mode_owned: false,
                project: project.clone(),
            };
            assert!(shell.update(cx, |s, cx| request.wanted(s, window, cx)));
            project.update(cx, |p, cx| {
                p.accept_selection(&Target::Scores(ids), window, cx)
            });
            assert!(!shell.update(cx, |s, cx| request.wanted(s, window, cx)));
        });
    }
}
