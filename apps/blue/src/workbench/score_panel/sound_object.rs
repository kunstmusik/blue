//! Workbench owns text publication and the native AudioFile chooser.
use super::super::{
    EditOwner, Playback, ProjectOperation, Workbench,
    bsb::{BsbSurface, MachineOperation},
    drafts::report_draft_error,
    orchestra::FinishField,
    sound_object_editor::{Request, Scope, SoundObjectEditor, machine::Action},
};
use crate::workbench::timeline::audio::import::PreparedCopy;
use blue_data::project::{SoundObjectContent, SoundObjectEdit};
use gpui_kit::{component::WindowExt, *};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct Browse {
    scope: Scope,
    audio_root: PathBuf,
    audio_revoked: Arc<AtomicBool>,
    project_file: Option<PathBuf>,
    copy_folder: Option<String>,
    token: Arc<AtomicBool>,
}

enum SelectedAudio {
    Reference(blue_host::TrackAudioFile, String),
    Copy(Box<PreparedCopy>),
}

impl Workbench {
    pub(in crate::workbench) fn sound_object_draft(&self, cx: &App) -> bool {
        self.score_panel()
            .is_some_and(|panel| panel.sound_object.read(cx).has_pending_draft(cx))
    }

    pub(in crate::workbench) fn discard_sound_object(
        &self,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(panel) = self.score_panel() else {
            return false;
        };
        self.in_panel_window(panel.id, window, cx, |window, cx| {
            panel
                .sound_object
                .update(cx, |view, cx| view.discard(window, cx));
        })
        .is_some()
    }

    pub(super) fn settle_sound_object(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.publish_sound_object(false, window, cx)
    }

    fn publish_sound_object(
        &mut self,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.score_panel() else {
            return true;
        };
        let view = panel.sound_object.clone();
        view.update(cx, |view, cx| {
            if view.cancel_jmask_drag() || view.cancel_waveform_drag() {
                cx.notify();
            }
        });
        if view.read(cx).track_field_pending(cx) {
            return self.settle_track_field(&view, window, cx);
        }
        let patch = match view.read(cx).prepare(cx) {
            Ok(Some(patch)) => patch,
            Ok(None) => {
                return !view.read(cx).machine_surface().read(cx).pending_field(cx)
                    || self.discard_sound_object(window, cx);
            }
            Err(error) => {
                report_draft_error(&error, window, cx);
                return false;
            }
        };
        let command = ProjectOperation::SoundObject(patch).into();
        view.update(cx, |view, _| view.begin_text_publication());
        let accepted = if automatic {
            self.run_automatic_project_command(command, EditOwner::Project, window, cx)
        } else {
            self.run_project_command(command, window, cx)
        };
        view.update(cx, |view, cx| view.finish_text_publication(accepted, cx));
        if !accepted {
            return false;
        }
        // Canonical decimals and numeric no-ops can leave raw field text
        // different even when submission succeeded. Refresh in its own frame.
        !view.read(cx).has_draft(cx) || self.discard_sound_object(window, cx)
    }

    fn settle_track_field(
        &mut self,
        view: &Entity<SoundObjectEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self
            .score_panel()
            .is_some_and(|panel| panel.sound_object == *view)
        {
            return false;
        }
        match view.read(cx).prepare_track_field(cx) {
            Ok(Some(patch)) => {
                if !self.run_project_command(ProjectOperation::AudioClip(patch).into(), window, cx)
                {
                    return false;
                }
            }
            Ok(None) => {}
            Err(error) => {
                view.update(cx, |view, cx| view.track_field_error(error, cx));
                return false;
            }
        }
        view.update(cx, |view, cx| view.clear_track_field(cx));
        true
    }

    pub(super) fn finish_machine_interface_field(
        &mut self,
        surface: &Entity<BsbSurface>,
        finish: &FinishField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking || !self.score_panel_in(window, cx) {
            return;
        }
        let Some(panel) = self.score_panel() else {
            return;
        };
        let editor = panel.sound_object.read(cx);
        if editor.machine_surface() == surface
            && surface.read(cx).field_id() == Some(finish.0)
            && editor.machine_bsb_apply_scope(window, cx).is_some()
        {
            self.settle_sound_object(window, cx);
        }
    }

    pub(super) fn request_machine_interface(
        &mut self,
        surface: &Entity<BsbSurface>,
        request: &MachineOperation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking || !self.score_panel_in(window, cx) {
            return;
        }
        let Some(panel) = self.score_panel() else {
            return;
        };
        let editor = panel.sound_object.read(cx);
        if editor.machine_surface() != surface
            || !editor.machine_scope_current(&request.scope, window, cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
        {
            return;
        }
        if self.run_project_command(
            ProjectOperation::SoundObject(request.patch.clone()).into(),
            window,
            cx,
        ) {
            request.publish_cut(cx);
        }
    }

    pub(super) fn request_sound_object(
        &mut self,
        view: &Entity<SoundObjectEditor>,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Request::Idle(scope) = request {
            if !self.picking
                && !window.has_active_dialog(cx)
                && view.read(cx).idle_edit_allowed(window, cx)
                && self.score_panel_in(window, cx)
                && self
                    .score_panel()
                    .is_some_and(|panel| panel.sound_object == *view)
                && scope.current(view.read(cx), window, cx)
            {
                self.publish_sound_object(true, window, cx);
            }
            return;
        }
        if let Request::Test(scope) = request {
            if !self.picking
                && self
                    .score_panel()
                    .is_some_and(|panel| panel.sound_object == *view)
            {
                self.test_score_object(
                    &super::super::score_preview::Request::sound_object(scope, window, cx),
                    window,
                    cx,
                );
            }
            return;
        }
        if let Request::Machine(scope, action) = request {
            if self.picking
                || !self.owns_project_window(window, cx)
                || !self
                    .score_panel()
                    .is_some_and(|panel| panel.sound_object == *view)
                || !view.read(cx).machine_scope_current(scope, window, cx)
            {
                return;
            }
            match action {
                Action::Apply => {
                    self.settle_sound_object(window, cx);
                }
                Action::SwitchTab(tab) => {
                    if self.settle_sound_object(window, cx) {
                        view.update(cx, |view, cx| view.switch_machine_tab(*tab, window, cx));
                    }
                }
                Action::SelectOpcode(rows) => {
                    if self.settle_sound_object(window, cx) {
                        view.update(cx, |view, cx| {
                            view.select_machine_opcode_rows(rows, window, cx)
                        });
                    }
                }
                Action::ApplyAudio(press) => {
                    if window.has_active_dialog(cx)
                        || !view.read(cx).machine_apply_current(press, cx)
                    {
                        return;
                    }
                    let target = scope.binding.target.clone();
                    if self.settle_sound_object(window, cx) {
                        self.apply_machine_audio(target, window, cx);
                    }
                }
                Action::Commit(edit) => {
                    if !view.read(cx).has_draft(cx) {
                        self.run_project_command(
                            ProjectOperation::SoundObject(scope.binding.patch(edit.clone())).into(),
                            window,
                            cx,
                        );
                    }
                }
                Action::OpcodeList { edit, select, cut } => {
                    if !view.read(cx).has_draft(cx)
                        && self.run_project_command(
                            ProjectOperation::SoundObject(scope.binding.patch(
                                blue_data::project::MachineEdit::Opcode { edit: edit.clone() },
                            ))
                            .into(),
                            window,
                            cx,
                        )
                    {
                        if let Some(definition) = cut {
                            super::super::opcodes::Clipboard(definition.clone()).publish(cx);
                        }
                        let moved_group =
                            matches!(edit, blue_data::project::ProjectOpcodeEdit::MoveMany { .. });
                        let range = select.map(|first| {
                            let count = match edit {
                                blue_data::project::ProjectOpcodeEdit::Insert {
                                    definitions,
                                    ..
                                } => definitions.len(),
                                _ => 1,
                            };
                            (first, count)
                        });
                        if range.is_some() || moved_group {
                            view.update(cx, |editor, cx| {
                                editor.select_machine_opcode_after_edit(
                                    &scope.binding.target,
                                    range,
                                    moved_group,
                                    window,
                                    cx,
                                );
                            });
                        }
                    }
                }
            }
            return;
        }
        if let Request::TrackClip(scope, action) = request {
            use crate::workbench::sound_object_editor::track_clip::Action;
            if self.picking
                || !self.score_panel_in(window, cx)
                || !self
                    .score_panel()
                    .is_some_and(|panel| panel.sound_object == *view)
                || !view.read(cx).track_scope_current(scope, window, cx)
            {
                return;
            }
            match action {
                Action::Preview => self.audition_score_from_clip(scope.clone(), window, cx),
                Action::Edit(patch) | Action::Nudge(patch, ..) => {
                    if let Action::Nudge(_, focus, _) = action
                        && (!window.is_window_active() || !focus.is_focused(window))
                    {
                        return;
                    }
                    if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
                        return;
                    }
                    // Publication may synchronously refresh the selection. Scope
                    // focus retention to this command and retract it on failure.
                    if let Action::Nudge(_, _, range) = action {
                        view.update(cx, |editor, _| {
                            editor.publishing_nudge(scope, Some(range.clone()))
                        });
                    }
                    if !self.run_project_command(
                        ProjectOperation::AudioClip(patch.clone()).into(),
                        window,
                        cx,
                    ) && matches!(action, Action::Nudge(..))
                    {
                        view.update(cx, |editor, _| editor.publishing_nudge(scope, None));
                    }
                }
                Action::FinishField(id) => {
                    if view.read(cx).track_field_is_current(*id, cx) && !self.timeline_renaming(cx)
                    {
                        self.settle_track_field(view, window, cx);
                    }
                }
            }
            return;
        }
        if let Request::CommitTrackerColumns {
            scope,
            content,
            form,
        } = request
        {
            let Some(dialog) = form.upgrade() else { return };
            let result = if self.picking
                || !self.sound_object_is_current(view, scope, window, cx)
                || !dialog.read(cx).ready(window, cx)
            {
                Err(
                    "The selected Tracker changed. Reopen Track Properties to apply an edit."
                        .into(),
                )
            } else {
                let operation = ProjectOperation::SoundObject(scope.binding.patch(
                    SoundObjectEdit::SetContent {
                        content: content.clone(),
                    },
                ));
                let command = crate::project::Command::Operation(
                    Box::new(operation),
                    "Edit Tracker Track Properties",
                );
                if self.run_project_command(command, window, cx) {
                    Ok(())
                } else {
                    let message = match &self.playback {
                        Playback::Project(project) => project.read(cx).message.clone(),
                        _ => String::new(),
                    };
                    Err(if message.is_empty() {
                        "The edit could not be applied. Finish any pending project edit and try again."
                            .into()
                    } else {
                        message
                    })
                }
            };
            dialog.update(cx, |dialog, cx| dialog.published(result, window, cx));
            return;
        }
        let scope = match request {
            Request::Machine(..)
            | Request::TrackClip(..)
            | Request::Idle(_)
            | Request::Test(_)
            | Request::CommitTrackerColumns { .. } => {
                unreachable!("handled separately")
            }
            Request::Apply(scope)
            | Request::Browse(scope)
            | Request::CommitContent(scope, _)
            | Request::CommitLine { scope, .. } => scope,
        };
        if self.picking || !self.sound_object_is_current(view, scope, window, cx) {
            return;
        }
        if let Request::CommitLine {
            content, active, ..
        } = request
        {
            if !view.read(cx).has_draft(cx)
                && self.run_project_command(
                    ProjectOperation::SoundObject(scope.binding.patch(
                        SoundObjectEdit::SetContent {
                            content: content.clone(),
                        },
                    ))
                    .into(),
                    window,
                    cx,
                )
            {
                view.update(cx, |view, cx| view.line_commit_applied(*active, window, cx));
            }
            return;
        }
        if let Request::CommitContent(_, content) = request {
            if !view.read(cx).has_draft(cx) {
                self.run_project_command(
                    ProjectOperation::SoundObject(scope.binding.patch(
                        SoundObjectEdit::SetContent {
                            content: content.clone(),
                        },
                    ))
                    .into(),
                    window,
                    cx,
                );
            }
            return;
        }
        if matches!(request, Request::Apply(_)) {
            self.settle_sound_object(window, cx);
            return;
        }
        if view.read(cx).has_draft(cx) {
            view.update(cx, |view, cx| {
                view.report("Finish the Csound edit before choosing a file.".into(), cx)
            });
            return;
        }
        let SoundObjectContent::AudioFile { file_path, .. } = &scope.binding.content else {
            return;
        };
        if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            return;
        }
        let current_audio_path = file_path.clone();
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.read(cx);
        let Some((audio_root, audio_revoked)) = project
            .track_audio_root()
            .map(PathBuf::from)
            .zip(project.audio_grant().cloned())
        else {
            view.update(cx, |view, cx| view.report(
                "Open the project with access to its audio folder before choosing a sound file.".into(), cx
            ));
            return;
        };
        let project_file = project.path().map(PathBuf::from);
        let copy_folder = project
            .project_properties()
            .filter(|p| project_file.is_some() && p.copy_to_media)
            .map(|p| p.media_folder.clone());
        let Some(updated) = view.update(cx, |view, cx| view.begin_browse(window, cx)) else {
            return;
        };
        if updated.binding.document != scope.binding.document
            || updated.binding.target != scope.binding.target
        {
            return;
        }
        let token = Arc::new(AtomicBool::new(false));
        self.audio_lookups.browse.start(&token);
        let capture = Browse {
            scope: updated,
            audio_root,
            audio_revoked,
            project_file,
            copy_folder,
            token: token.clone(),
        };
        let host = window.window_handle();
        let view = view.downgrade();
        self.picking = true;
        let executor = cx.background_executor().clone();
        let project_folder = capture
            .project_file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| Some(capture.audio_root.clone()));
        let starting_folder = crate::file_dialog::resolve_current_path(
            &current_audio_path,
            project_folder.as_deref(),
        );
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::AUDIO_FILE_OBJECT
                .request()
                .starting_folder(starting_folder)
                .project_folder(project_folder),
            window,
            cx,
        );
        cx.spawn(async move |shell, cx| {
            let choice = picker.await;
            let _ = shell.update(cx, |shell, cx| {
                shell.picking = false;
                cx.notify();
            });
            let current = host.update(cx, |_, window, cx| {
                shell
                    .upgrade()
                    .zip(view.upgrade())
                    .is_some_and(|(shell, view)| {
                        shell.read(cx).browse_current(&view, &capture, window, cx)
                    })
            });
            if !matches!(current, Ok(true)) {
                let _ = shell.update(cx, |shell, _| {
                    shell.audio_lookups.browse.abandon(&token);
                });
                return;
            }
            let result = match choice {
                Ok(Some(paths)) if paths.len() == 1 => {
                    let root = capture.audio_root.clone();
                    let audio_revoked = capture.audio_revoked.clone();
                    let project = capture.project_file.clone();
                    let copy_folder = capture.copy_folder.clone();
                    let cancelled = token.clone();
                    executor
                        .spawn(async move {
                            let path = &paths[0];
                            let options = blue_host::Options {
                                audio_root: Some(root),
                                audio_revoked,
                                cancelled,
                                ..Default::default()
                            };
                            if let Some((file, folder)) =
                                project.as_deref().zip(copy_folder.as_deref())
                            {
                                PreparedCopy::stage(path, file, folder, &options)
                                    .map(|copy| SelectedAudio::Copy(Box::new(copy)))
                                    .map_err(|error| error.to_string())
                            } else {
                                let selected = blue_host::select_track_audio(
                                    path,
                                    project.as_deref(),
                                    &options,
                                )
                                .map_err(|error| error.to_string())?;
                                let name = path
                                    .file_name()
                                    .and_then(|name| name.to_str())
                                    .ok_or("Choose a sound file with a valid filename.")?;
                                Ok(SelectedAudio::Reference(selected, name.to_owned()))
                            }
                        })
                        .await
                }
                Ok(_) => {
                    let _ = shell.update(cx, |shell, _| {
                        shell.audio_lookups.browse.finish(&token);
                    });
                    return;
                }
                Err(error) => Err(error.to_string()),
            };
            let delivered = host.update(cx, |_, window, cx| {
                let Some(view) = view.upgrade() else {
                    return false;
                };
                shell
                    .update(cx, |shell, cx| {
                        shell.finish_audio_browse(&view, capture, result, window, cx);
                    })
                    .is_ok()
            });
            if !matches!(delivered, Ok(true)) {
                let _ = shell.update(cx, |shell, _| {
                    shell.audio_lookups.browse.abandon(&token);
                });
            }
        })
        .detach();
    }

    fn sound_object_is_current(
        &self,
        view: &Entity<SoundObjectEditor>,
        scope: &Scope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.score_panel_in(window, cx)
            && self
                .score_panel()
                .is_some_and(|panel| panel.sound_object == *view)
            && view.read(cx).current(scope, window, cx)
    }

    fn browse_current(
        &self,
        view: &Entity<SoundObjectEditor>,
        capture: &Browse,
        window: &Window,
        cx: &App,
    ) -> bool {
        let Playback::Project(project) = &self.playback else {
            return false;
        };
        let project = project.read(cx);
        let copy_folder = project
            .project_properties()
            .filter(|p| capture.project_file.is_some() && p.copy_to_media)
            .map(|p| p.media_folder);
        !self.picking
            && !capture.token.load(Ordering::Acquire)
            && !capture.audio_revoked.load(Ordering::Acquire)
            && project
                .audio_grant()
                .is_some_and(|grant| Arc::ptr_eq(grant, &capture.audio_revoked))
            && self.sound_object_is_current(view, &capture.scope, window, cx)
            && project.track_audio_root() == Some(capture.audio_root.as_path())
            && project.path() == capture.project_file.as_deref()
            && copy_folder.as_deref() == capture.copy_folder.as_deref()
            && !self.competing_project_draft(cx)
            && !self.timeline_renaming(cx)
    }

    fn finish_audio_browse(
        &mut self,
        view: &Entity<SoundObjectEditor>,
        capture: Browse,
        result: Result<SelectedAudio, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.browse_current(view, &capture, window, cx) {
            self.audio_lookups.browse.abandon(&capture.token);
            return;
        }
        if !self.audio_lookups.browse.finish(&capture.token) {
            return;
        }
        match result {
            Ok(SelectedAudio::Reference(media, name)) => {
                let patch = capture
                    .scope
                    .binding
                    .patch(SoundObjectEdit::ReplaceAudioFileSource {
                        file_path: media.path.clone(),
                        name,
                    });
                if self.apply_project_command(
                    ProjectOperation::SoundObject(patch).into(),
                    window,
                    cx,
                ) {
                    view.update(cx, |view, cx| view.audio_selected(media, cx));
                }
            }
            Ok(SelectedAudio::Copy(copy)) => {
                if let Err(error) = copy.adopt(|media, fallback_name| {
                    let name = Path::new(&media.path)
                        .file_name()
                        .and_then(|part| part.to_str())
                        .filter(|part| !part.is_empty())
                        .unwrap_or(fallback_name)
                        .to_owned();
                    let patch =
                        capture
                            .scope
                            .binding
                            .patch(SoundObjectEdit::ReplaceAudioFileSource {
                                file_path: media.path.clone(),
                                name,
                            });
                    let applied = self.apply_project_command(
                        ProjectOperation::SoundObject(patch).into(),
                        window,
                        cx,
                    );
                    if applied {
                        view.update(cx, |view, cx| view.audio_selected(media, cx));
                    }
                    applied
                }) {
                    view.update(cx, |view, cx| view.report(error.to_string(), cx));
                }
            }
            Err(error) => view.update(cx, |view, cx| view.report(error, cx)),
        }
    }
}
