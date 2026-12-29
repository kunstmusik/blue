//! An empty project cannot get a grant through missing-media discovery.
//! Keep the original Score placement alive only for this one folder request.
use super::*;
use crate::workbench::{files, missing_audio};

struct PendingImport {
    file: PathBuf,
    scope: StructureScope,
    target: String,
    choice: MediaChoice,
    copy_target: Option<(String, u32)>,
    prompt: Option<u64>,
    token: Arc<AtomicBool>,
}

impl PendingImport {
    fn current(&self, timeline: &Timeline, window: &mut Window, cx: &mut App) -> bool {
        let project = timeline.project.read(cx);
        !self.token.load(Ordering::Acquire)
            && project.path() == Some(self.file.as_path())
            && project.track_audio_root().is_none()
            && project.prompt_epoch() == self.prompt
            && !project.script_prompt_open()
            && timeline.track_copy_target == self.copy_target
            && timeline.structure_current(&self.scope, window, cx)
            && timeline.media_target_exists(&self.target, self.choice)
            && !timeline.inline_draft_blocked(cx)
            && !window.has_active_prompt()
            && timeline.owner.upgrade().is_some_and(|owner| {
                owner.update(cx, |owner, cx| {
                    !owner.retired
                        && !owner.frame_prompt_active(cx)
                        && !owner.competing_project_draft(cx)
                        && !owner.project_has_modal(window, cx)
                })
            })
    }
}

impl Timeline {
    pub(super) fn request_import_folder(
        &mut self,
        file: PathBuf,
        scope: StructureScope,
        target: String,
        choice: MediaChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        // Recovery and abandoned-file review have priority during open.
        if owner.read(cx).audio_open_pending || owner.read(cx).picking {
            return;
        }
        let host = window.window_handle();
        let request = PendingImport {
            file,
            scope,
            target,
            choice,
            copy_target: self.track_copy_target.clone(),
            prompt: self.project.read(cx).prompt_epoch(),
            token: self.audio_picker.begin(host),
        };
        if !request.current(self, window, cx) {
            return;
        }
        owner.update(cx, |owner, _| owner.picking = true);
        let owner = owner.downgrade();
        let purpose = if self
            .project
            .read(cx)
            .project_properties()
            .is_some_and(|p| p.copy_to_media)
        {
            missing_audio::FolderUse::CopyImport
        } else {
            missing_audio::FolderUse::LinkImport
        };
        let question = missing_audio::audio_folder_consent(purpose, window, cx);
        cx.spawn(async move |timeline, cx| {
            let picker = if question.await {
                host.update(cx, |_, window, cx| {
                    let view = timeline.upgrade()?;
                    if !view.update(cx, |view, cx| request.current(view, window, cx)) {
                        return None;
                    }
                    Some(missing_audio::choose_audio_folder(
                        &request.file,
                        purpose,
                        window,
                        cx,
                    ))
                })
                .ok()
                .flatten()
            } else {
                None
            };
            let result = match picker {
                Some(picker) => picker.await,
                None => Ok(None),
            };
            // Closing a detached Score can retire the host before the reply.
            let _ = owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            if matches!(result, Ok(None)) {
                return;
            }
            let _ = host.update(cx, |_, window, cx| {
                let _ = timeline.update(cx, |view, cx| {
                    if !request.current(view, window, cx) {
                        return;
                    }
                    match result {
                        Ok(Some(root)) => {
                            view.project
                                .update(cx, |editor, cx| editor.grant_audio_folder(root, cx));
                            view.pick_audio(
                                request.scope,
                                request.target,
                                request.choice,
                                window,
                                cx,
                            );
                        }
                        Err(error) => files::alert(
                            &format!("Cannot open the audio folder. {error}"),
                            window,
                            cx,
                        ),
                        Ok(None) => {}
                    }
                });
            });
        })
        .detach();
    }
}
