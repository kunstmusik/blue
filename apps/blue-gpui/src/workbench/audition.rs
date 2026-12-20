//! Audition owns a detached score and an ordinary Player preparation token.
//! Never publish the detached CSD, host observations or live edit bindings
//! into the full project.
use super::{Playback, Workbench};
use gpui_kit::{App, Context, Window, component::WindowExt};
use std::sync::{Arc, atomic::Ordering};

fn targets_for(project: &crate::project::ProjectEditor) -> Vec<String> {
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
            && (editor.inspected_object().is_some() || !editor.score_selection().is_empty())
            && editor.transport().is_some()
    }

    pub(super) fn audition_score(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        if !self.settle_timeline_edits(window, cx) || !self.can_audition(cx) {
            return;
        }
        if project.read(cx).pending(cx)
            && !self.apply_project_command(super::Command::Apply, window, cx)
        {
            return;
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
