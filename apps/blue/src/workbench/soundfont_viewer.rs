//! One read-only SoundFont inspector per workbench.
mod split;
mod view;

use blue_host::soundfont::{self, InspectError, SoundFontInfo};
use gpui_kit::*;
use std::{path::PathBuf, sync::Arc};

#[cfg(test)]
pub(super) mod tests;

struct Inspection {
    generation: u64,
    source: InspectionSource,
}

enum InspectionSource {
    Native(PathBuf),
    Listed(blue_host::file_manager::Entry),
}

pub(super) struct SoundFontViewer {
    focus: FocusHandle,
    path: Option<PathBuf>,
    info: Option<Arc<SoundFontInfo>>,
    error: Option<String>,
    wide: bool,
    choosing: bool,
    reading: bool,
    generation: u64,
    worker_busy: bool,
    queued: Option<Inspection>,
    instrument_scroll: UniformListScrollHandle,
    preset_scroll: UniformListScrollHandle,
    split: split::Split,
}

impl SoundFontViewer {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            path: None,
            info: None,
            error: None,
            wide: false,
            choosing: false,
            reading: false,
            generation: 0,
            worker_busy: false,
            queued: None,
            instrument_scroll: UniformListScrollHandle::new(),
            preset_scroll: UniformListScrollHandle::new(),
            split: split::Split::new(cx),
        }
    }

    pub(in crate::workbench) fn reset_split(&mut self, cx: &mut Context<Self>) {
        self.split.reset();
        cx.notify();
    }

    /// Accept the same native path from the picker, file drop and File Manager.
    pub(super) fn open_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !soundfont::is_soundfont_path(&path) {
            self.report(InspectError::Extension.to_string(), cx);
            return;
        }
        let path = match std::path::absolute(&path) {
            Ok(path) => path,
            Err(error) => {
                self.report(format!("Could not resolve the SoundFont path: {error}"), cx);
                return;
            }
        };

        self.generation += 1;
        self.path = Some(path.clone());
        self.info = None;
        self.error = None;
        self.choosing = false;
        self.reading = true;
        self.instrument_scroll = UniformListScrollHandle::new();
        self.preset_scroll = UniformListScrollHandle::new();
        self.queued = Some(Inspection {
            generation: self.generation,
            source: InspectionSource::Native(path),
        });
        self.start_worker(cx);
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn requested_path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    pub(super) fn cancel_picker(&mut self, cx: &mut Context<Self>) {
        if self.choosing {
            self.generation += 1;
            self.choosing = false;
            cx.notify();
        }
    }

    /// Clear this retained panel when its tab closes. In-flight blocking I/O can
    /// finish, but its result can no longer publish.
    pub(in crate::workbench) fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.choosing = false;
        self.reading = false;
        self.queued = None;
        self.path = None;
        self.info = None;
        self.error = None;
        cx.notify();
    }

    fn start_worker(&mut self, cx: &mut Context<Self>) {
        if self.worker_busy {
            return;
        }
        let Some(Inspection { generation, source }) = self.queued.take() else {
            return;
        };
        self.worker_busy = true;
        let worker = cx.background_executor().spawn(async move {
            let path = match source {
                InspectionSource::Native(path) => Ok(path),
                InspectionSource::Listed(entry) => {
                    entry.revalidate().map_err(|error| error.to_string())
                }
            };
            match path {
                Ok(path) => {
                    let result = soundfont::inspect(&path).map_err(|error| error.to_string());
                    (Some(path), result)
                }
                Err(error) => (None, Err(error)),
            }
        });
        cx.spawn(async move |viewer, cx| {
            let result = worker.await;
            let _ = viewer.update(cx, |viewer, cx| {
                viewer.worker_busy = false;
                if generation == viewer.generation {
                    viewer.reading = false;
                    let (path, result) = result;
                    if let Some(path) = path {
                        viewer.path = Some(path);
                        viewer.info = None;
                    }
                    match result {
                        Ok(info) => viewer.info = Some(Arc::new(info)),
                        Err(error) => viewer.error = Some(error),
                    }
                    cx.notify();
                }
                // If more requests arrived, inspect only the newest path.
                viewer.start_worker(cx);
            });
        })
        .detach();
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing || self.reading {
            return;
        }
        self.choosing = true;
        self.error = None;
        self.generation += 1;
        let generation = self.generation;
        let picker = crate::file_dialog::open_paths(
            crate::file_dialog::specs::SOUNDFONT
                .request()
                .starting_folder(self.path.clone()),
            window,
            cx,
        );
        cx.notify();
        cx.spawn(async move |viewer, cx| {
            let selection = picker.await;
            let _ = viewer.update(cx, |viewer, cx| {
                if generation != viewer.generation {
                    return;
                }
                viewer.choosing = false;
                match selection {
                    Ok(Some(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            viewer.open_file(path, cx);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => viewer.report(error.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn drop_listed(&mut self, entry: blue_host::file_manager::Entry, cx: &mut Context<Self>) {
        if entry.kind != blue_host::file_manager::Kind::File
            || !soundfont::is_soundfont_path(&entry.path)
        {
            self.report(InspectError::Extension.to_string(), cx);
            return;
        }
        self.generation += 1;
        self.choosing = false;
        self.reading = true;
        self.error = None;
        self.instrument_scroll = UniformListScrollHandle::new();
        self.preset_scroll = UniformListScrollHandle::new();
        self.queued = Some(Inspection {
            generation: self.generation,
            source: InspectionSource::Listed(entry),
        });
        self.start_worker(cx);
        cx.notify();
    }

    fn drop_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        if let Some(path) = paths.paths().first() {
            self.open_file(path.clone(), cx);
        } else {
            self.report(
                "Could not read the dropped file path. Try Choose file instead.".into(),
                cx,
            );
        }
    }

    fn report(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn copy_path(&self, cx: &mut App) {
        if let Some(path) = &self.path {
            cx.write_to_clipboard(ClipboardItem::new_string(path.to_string_lossy().into()));
        }
    }
}

impl Focusable for SoundFontViewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
