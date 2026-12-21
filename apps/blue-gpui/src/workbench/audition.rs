//! Audition owns a detached score and an ordinary Player preparation token.
//! Never publish the detached CSD, host observations or live edit bindings
//! into the full project.
use super::{Playback, Workbench, sound_object_editor::track_clip::Scope as ClipPreview};
use gpui_kit::{App, Context, Window, component::WindowExt};
use std::sync::{Arc, atomic::Ordering};

fn targets_for(project: &crate::project::ProjectEditor) -> Vec<String> {
    if let Some(id) = project.selected_track_clip() {
        return vec![id.to_owned()];
    }
    match project.inspected_object() {
        Some(key) => vec![key.to_opaque_id()],
        None => project.score_selection().to_vec(),
    }
}

impl Workbench {
    pub(super) fn can_audition(&self, cx: &App) -> bool {
        let Playback::Project(editor) = &self.playback else {
            return false;
        };
        let editor = editor.read(cx);
        self.offline.is_none()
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
                || !editor.score_selection().is_empty())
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
        if self.player.read(cx).clips_status().is_some() {
            super::files::alert(
                "Stop Project Audio or the launcher before auditioning a selection.",
                window,
                cx,
            );
            return;
        }
        let project = project.clone();
        let targets = targets_for(project.read(cx));
        let is_clip = project.read(cx).selected_track_clip().is_some();
        if is_clip {
            if project.read(cx).pending(cx)
                || self.competing_project_draft(cx)
                || self.timeline_renaming(cx)
            {
                super::files::alert(
                    "Apply or discard pending edits before previewing the AudioClip.",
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
        let (Some(scope), Some((mut host, document))) =
            (editor.playback_scope(), editor.disk_snapshot())
        else {
            return;
        };
        let token = self.player.update(cx, |player, cx| {
            cx.notify();
            player.prepare()
        });
        let jobs = self.player.read(cx).generation.clone();
        let selection = targets.clone();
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
            let transport = doc.transport().ok_or("Audition timing is unavailable.")?;
            plan.map(|plan| (Arc::new(plan), transport))
        });
        cx.spawn_in(window, async move |shell, cx| {
            let result = worker.await;
            let _ = cx.update(|window, cx| {
                let _=shell.update(cx,|shell,cx| {
                let valid = Self::owns_window(window, cx)
                    && shell.offline.is_none()
                    && preview.as_ref().is_none_or(|p| shell.clip_preview_current(p,window,cx))
                    && (!is_clip || (!shell.competing_project_draft(cx) && !shell.timeline_renaming(cx)))
                    && !token.load(Ordering::Acquire)
                    && matches!(&shell.playback, Playback::Project(current) if current==&project)
                    && project.read(cx).editor_revision()==epoch
                    && !project.read(cx).pending(cx)
                    && !project.read(cx).prompt_active()
                    && targets_for(project.read(cx)) == targets
                    && project.read(cx).playback_scope().as_ref() == Some(&scope);
                shell.player.update(cx, |player, cx| {
                    if !valid {
                        if player.cancel_preparation(&token) {
                            cx.notify();
                        }
                    } else if player.finish_preparation(&token, &result) {
                        if let Ok((plan,transport)) = result {
                            player.start_audition(plan,transport,scope.directory(),cx);
                        }
                        cx.notify();
                    }
                });
            });
            });
        })
        .detach();
    }
}
