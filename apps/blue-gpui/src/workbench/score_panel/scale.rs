//! The chooser belongs to this workbench. The request retains only the
//! original roll binding and must still be current after both awaits.
use super::super::{
    ProjectOperation, Workbench, files,
    piano_roll::{PianoRollEditor, PianoScaleCompletion, PianoScaleRequest},
};
use blue_data::project::PianoRollEdit;
use gpui_kit::*;
use std::{fs, io::Read, path::Path};

fn read_scale(path: &Path) -> Result<String, String> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("scl"))
    {
        return Err("Choose a Scala file with a .scl extension.".into());
    }
    let read_error = |err| format!("Cannot read Scala file {}: {err}", path.display());
    if !path.metadata().map_err(read_error)?.is_file() {
        return Err("Choose a regular Scala file.".into());
    }
    let mut bytes = Vec::new();
    let limit = 1024 * 1024;
    fs::File::open(path)
        .map_err(read_error)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(read_error)?;
    if bytes.len() as u64 > limit {
        return Err("The Scala file exceeds 1 MiB.".into());
    }
    String::from_utf8(bytes).map_err(|_| "The Scala file must be UTF-8 text.".into())
}

impl Workbench {
    pub(super) fn request_scale(
        &mut self,
        view: &Entity<PianoRollEditor>,
        request: &PianoScaleRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking
            || !self.score_panel_in(window, cx)
            || !self.score_panel().is_some_and(|p| p.piano_roll == *view)
            || !view.read(cx).scale_request_is_current(request, cx)
            || !self.settle_timeline_edits(window, cx)
        {
            return;
        }
        let Some(token) = view.read(cx).scale_completion(request, cx) else {
            return;
        };
        if request.reset() {
            let patch = token.binding().patch(PianoRollEdit::ResetScale {});
            self.project_command(ProjectOperation::PianoRoll(patch).into(), window, cx);
            return;
        }
        self.picking = true;
        let project_folder = match &self.playback {
            super::super::Playback::Project(project) => project
                .read(cx)
                .directory()
                .map(std::path::Path::to_path_buf),
            _ => None,
        };
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::SCALE
                .request()
                .project_folder(project_folder),
            window,
            cx,
        );
        let executor = cx.background_executor().clone();
        let host = window.window_handle();
        cx.spawn(async move |shell, cx| {
            let choice = picker.await.map_err(|e| e.to_string());
            // The native prompt is gone. A slow read must not block Save or a
            // newer chooser, and its eventual reply must never release their lock.
            let _ = shell.update(cx, |shell, cx| {
                shell.picking = false;
                cx.notify();
            });
            let active = host.update(cx, |_, window, cx| {
                shell.update(cx, |shell, cx| shell.scale_current(&token, window, cx))
            });
            if !matches!(active, Ok(Ok(true))) {
                return;
            }
            let result = match choice {
                Ok(Some(paths)) if paths.len() == 1 => {
                    executor.spawn(async move { read_scale(&paths[0]) }).await
                }
                Ok(_) => return,
                Err(error) => Err(error),
            };
            let _ = host.update(cx, |_, window, cx| {
                let _ = shell.update(cx, |shell, cx| {
                    shell.finish_scale_read(token, result, window, cx);
                });
            });
        })
        .detach();
    }

    pub(in crate::workbench) fn finish_scale_read(
        &mut self,
        token: PianoScaleCompletion,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.scale_current(&token, window, cx) {
            return;
        }
        match result {
            Ok(text) => {
                let patch = token.binding().patch(PianoRollEdit::ImportScale { text });
                self.project_command(ProjectOperation::PianoRoll(patch).into(), window, cx);
            }
            Err(error) => files::alert(&error, window, cx),
        }
    }

    fn scale_current(
        &self,
        token: &PianoScaleCompletion,
        window: &Window,
        cx: &Context<Self>,
    ) -> bool {
        self.score_panel_in(window, cx)
            && !self.property_draft(cx)
            && !self.timeline_renaming(cx)
            && self
                .score_panel()
                .is_some_and(|p| p.piano_roll.read(cx).scale_completion_is_current(token, cx))
    }
}
