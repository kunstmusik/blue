use super::{Input, ProjectEditor, Workbench, files::alert};
use crate::project::ProjectSession;
use blue_host::midi_import;
use gpui_kit::{component::WindowExt, *};
use std::path::PathBuf;

impl Workbench {
    pub(super) fn import_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        self.picking = true;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import MIDI File".into()),
        });
        let worker = cx.background_executor().clone();
        cx.spawn_in(window, async move |shell, cx| {
            let result = match selection.await {
                Ok(Ok(Some(mut paths))) => match paths.pop() {
                    Some(path) => worker.spawn(async move { prepare(path).map(Some) }).await,
                    None => Ok(None),
                },
                Ok(Ok(None)) => Ok(None),
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let prepared = shell.update_in(cx, |shell, window, cx| match result {
                Ok(Some((session, detail))) if Self::owns_window(window, cx) => {
                    let answer = window.prompt(
                        PromptLevel::Info,
                        "Import MIDI File",
                        Some(&detail),
                        &["Cancel", "Import"],
                        cx,
                    );
                    Some((session, answer))
                }
                Err(error) => {
                    shell.picking = false;
                    if Self::owns_window(window, cx) {
                        alert(&error, window, cx);
                    }
                    None
                }
                _ => {
                    shell.picking = false;
                    None
                }
            });
            if let Ok(Some((session, answer))) = prepared {
                let confirmed = matches!(answer.await, Ok(1));
                _ = shell.update_in(cx, |shell, window, cx| {
                    shell.picking = false;
                    if confirmed && Self::owns_window(window, cx) {
                        crate::open_workbench(Input::from(ProjectEditor::new(session)), cx);
                    }
                });
            }
        })
        .detach();
    }
}

fn prepare(path: PathBuf) -> Result<(ProjectSession, String), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
    {
        return Err("Choose a .mid or .midi file.".into());
    }
    let source = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let midi = midi_import::import_file(&path).map_err(|error| format!("{source}: {error}"))?;
    let detail = format!(
        "{source}\n\n{} notes across {} track/channel streams.\n\nOpen a new project with these notes and tempo changes. Assign instrument 1 before playing. Other MIDI events are skipped.\n\nUnmatched note-offs skipped: {}. Held notes closed at track end: {}.",
        midi.note_count, midi.stream_count, midi.unmatched_note_offs, midi.closed_note_ons,
    );
    let directory = path
        .parent()
        .ok_or("The MIDI file has no parent directory.")?;
    ProjectSession::from_source(
        midi.xml,
        directory.canonicalize().map_err(|e| e.to_string())?,
    )
    .map(|session| (session, detail))
}

#[cfg(test)]
mod tests;
