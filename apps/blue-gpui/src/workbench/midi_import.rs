//! Import MIDI into an independent project after reviewing stream mappings.
use super::{Workbench, files::alert};
use blue_host::midi_import::{MidiImportPreview, preview_file};
use gpui_kit::{
    component::{WindowExt, dialog::DialogEntrance},
    *,
};
use std::{path::PathBuf, sync::Arc};

mod dialog;
mod view;

use dialog::{MidiImportDialog, Origin};

impl Workbench {
    pub(super) fn import_midi(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        self.picking = true;
        let project_folder = match &self.playback {
            super::Playback::Project(project) => project
                .read(cx)
                .directory()
                .map(std::path::Path::to_path_buf),
            _ => None,
        };
        let selection = crate::file_dialog::open_paths(
            crate::file_dialog::specs::MIDI_IMPORT
                .request()
                .project_folder(project_folder),
            window,
            cx,
        );
        let worker = cx.background_executor().clone();
        cx.spawn_in(window, async move |shell, cx| {
            let result = match selection.await {
                Ok(Some(mut paths)) => match paths.pop() {
                    Some(path) => worker.spawn(async move { prepare(path).map(Some) }).await,
                    None => Ok(None),
                },
                Ok(None) => Ok(None),
                Err(error) => Err(error.to_string()),
            };
            let opened = shell.update_in(cx, |shell, window, cx| {
                if Self::owns_window(window, cx) {
                    match result {
                        Ok(Some((preview, directory))) if !window.has_active_dialog(cx) => {
                            shell.show_midi_import_preview(preview, directory, window, cx);
                            return;
                        }
                        Err(error) => alert(&error, window, cx),
                        _ => {}
                    }
                }
                shell.picking = false;
            });
            if opened.is_err() {
                let _ = shell.update(cx, |shell, _| shell.picking = false);
            }
        })
        .detach();
    }

    pub(in crate::workbench) fn show_midi_import_preview(
        &mut self,
        preview: MidiImportPreview,
        directory: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        self.picking = true;
        let origin = Origin::new(cx.weak_entity(), window);
        let dialog = cx.new(|cx| {
            MidiImportDialog::new(origin.clone(), Arc::new(preview), directory, window, cx)
        });
        let content = dialog.clone();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let cancel = content.downgrade();
            let close = origin.clone();
            dialog
                .centered()
                .entrance(DialogEntrance::None)
                .w(crate::style::unit(960.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.94))
                .p_0()
                .px(crate::style::unit(16.))
                .pt(crate::style::unit(16.))
                .gap_0()
                .rounded(crate::style::unit(8.))
                .bg(rgb(crate::style::palette::POPOVER))
                .border_color(rgba(crate::style::palette::MENU_BORDER))
                .title("MIDI Import Settings")
                .close_button(false)
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    let _ = cancel.update(cx, |dialog, cx| dialog.dismiss(window, cx));
                    false
                })
                .on_close(move |_, _, cx| close.release(cx))
                .child(content.clone())
        });
        dialog.update(cx, |dialog, cx| dialog.opened(id, window, cx));
    }
}

fn prepare(path: PathBuf) -> Result<(MidiImportPreview, PathBuf), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mid") || ext.eq_ignore_ascii_case("midi"))
    {
        return Err("Choose a .mid or .midi file.".into());
    }
    let source = path.file_name().unwrap_or_default().to_string_lossy();
    let preview = preview_file(&path).map_err(|error| format!("{source}: {error}"))?;
    let directory = path
        .parent()
        .ok_or("The MIDI file has no parent directory.")?
        .canonicalize()
        .map_err(|error| error.to_string())?;
    Ok((preview, directory))
}

#[cfg(test)]
mod tests;
