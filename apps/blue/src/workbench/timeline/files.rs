//! Files released on Score rows: a recording on a Track layer, or a saved
//! sound object on any layer. The ghost follows Electron's Track drop preview.
use super::{structure::StructureScope, *};
use crate::workbench::{file_drop, file_manager::FileDrag, library_transfer::Transfer};
use blue_host::{Options, select_track_audio};
use blue_host::{file_manager::Entry, libraries::LibraryType};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(super) const RECORDING: &[&str] = &["wav"];
pub(super) const SOUND_OBJECT: &[&str] = &["blueObject", "xml"];
/// Electron's preview length for a recording it has not measured. It measures
/// File Manager drags while they hover; external drags are never read.
const GHOST_BEATS: f64 = 4.;

#[derive(Clone, PartialEq)]
pub(super) struct FileGhost {
    pub(super) layer: String,
    pub(super) start: f64,
    pub(super) beats: f64,
}

/// The File Manager recording under the pointer and its length, once read.
pub(super) struct FileLength {
    entry: Rc<Entry>,
    seconds: Option<f64>,
}

fn preview_beats(transport: Option<&Transport>, start: f64, seconds: Option<f64>) -> f64 {
    seconds
        .zip(transport)
        .map(|(seconds, map)| map.project_beat_at(map.project_seconds_at(start) + seconds) - start)
        .filter(|beats| beats.is_finite() && *beats > 0.)
        .unwrap_or(GHOST_BEATS)
}

impl Timeline {
    /// Preview where a dragged recording would start on a root Track layer.
    pub(super) fn track_file_hover<E: InteractiveElement>(
        &self,
        element: E,
        layer: String,
        axis: Axis,
        cx: &Context<Self>,
    ) -> E {
        let external = layer.clone();
        element
            .on_drag_move(cx.listener(
                move |this, event: &DragMoveEvent<ExternalPaths>, window, cx| {
                    this.file_length = None;
                    let dragged = event.drag(cx).paths().to_vec();
                    let at = (event.bounds, event.event.position);
                    this.hover_file(&external, axis, at, &dragged, window, cx);
                },
            ))
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<FileDrag>, window, cx| {
                    let entry = event.drag(cx).0.clone();
                    let dragged = std::slice::from_ref(&entry.path);
                    let at = (event.bounds, event.event.position);
                    if at.0.contains(&at.1) {
                        this.measure_recording(&entry, window, cx);
                    }
                    this.hover_file(&layer, axis, at, dragged, window, cx);
                }),
            )
    }

    fn hover_file(
        &mut self,
        layer: &str,
        axis: Axis,
        (row, position): (Bounds<Pixels>, Point<Pixels>),
        dragged: &[PathBuf],
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let over = row.contains(&position)
            && self.scroll.bounds().contains(&position)
            && file_drop::offers(dragged, RECORDING);
        let ghost = over
            .then(|| self.paste_point(axis, layer.to_owned(), position.x, window, cx))
            .flatten()
            .map(|point| FileGhost {
                layer: point.layer,
                start: point.start,
                beats: preview_beats(
                    self.project.read(cx).transport(),
                    point.start,
                    self.file_length
                        .as_ref()
                        .filter(|length| dragged == std::slice::from_ref(&length.entry.path))
                        .and_then(|length| length.seconds),
                ),
            });
        // Each row reports every movement; only the hovered one may replace
        // another row's preview.
        let owned = self
            .file_ghost
            .as_ref()
            .is_some_and(|ghost| ghost.layer == layer);
        if (ghost.is_some() || owned) && self.file_ghost != ghost {
            self.file_ghost = ghost;
            cx.notify();
        }
    }

    /// Only File Manager entries can be inspected before release. Keep a
    /// distinct request for each drag, even when the same path is dragged again.
    fn measure_recording(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        if !file_drop::has_extension(&entry.path, RECORDING)
            || self
                .file_length
                .as_ref()
                .is_some_and(|l| *l.entry == *entry)
        {
            return;
        }
        let Some(transport) = self.project.read(cx).transport() else {
            return;
        };
        let expected = (transport.patch.document.clone(), transport.patch.revision);
        let root = crate::window_content_id(window, cx);
        let entry = Rc::new(entry.clone());
        self.file_length = Some(FileLength {
            entry: entry.clone(),
            seconds: None,
        });
        let source = (*entry).clone();
        let worker =
            cx.background_spawn(async move { recording_seconds(&source.revalidate().ok()?) });
        cx.spawn_in(window, async move |view, cx| {
            let seconds = worker.await;
            let _ = view.update_in(cx, |view, window, cx| {
                if crate::window_content_id(window, cx) == root
                    && view.curve_host(window, cx)
                    && view.project.read(cx).transport().is_some_and(|t| {
                        t.patch.document == expected.0 && t.patch.revision == expected.1
                    })
                {
                    view.measured(&entry, seconds, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn measured(
        &mut self,
        entry: &Rc<Entry>,
        seconds: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        let Some(length) = self
            .file_length
            .as_mut()
            .filter(|l| Rc::ptr_eq(&l.entry, entry))
        else {
            return;
        };
        length.seconds = seconds;
        if let Some(ghost) = &mut self.file_ghost {
            ghost.beats = preview_beats(self.project.read(cx).transport(), ghost.start, seconds);
            cx.notify();
        }
    }

    /// A drag that left the window or ended elsewhere takes its preview.
    pub(super) fn invalidate_file_ghost(&mut self, cx: &App) {
        if !cx.has_active_drag() {
            self.file_ghost = None;
            self.file_length = None;
        }
    }

    pub(super) fn file_ghost_marks(
        &self,
        section: &Section<'_>,
        layer: &str,
        axis: Axis,
    ) -> Vec<Div> {
        let Some(ghost) = self.file_ghost.as_ref().filter(|ghost| {
            section
                .layers
                .iter()
                .any(|row| row.key.to_opaque_id() == ghost.layer)
        }) else {
            return vec![];
        };
        let (left, width) = axis.bounds_at(ghost.start, ghost.beats);
        let mut marks = vec![
            div()
                .debug_selector(|| "score-file-guide".into())
                .absolute()
                .top_0()
                .bottom_0()
                .left(rems(left))
                .w(px(2.))
                .bg(rgb(palette::PRIMARY)),
        ];
        if ghost.layer == layer {
            marks.push(
                div()
                    .debug_selector(|| "score-file-ghost".into())
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(rems(left))
                    .w(rems(width))
                    .min_w(unit(4.))
                    .rounded(unit(2.))
                    .border_1()
                    .border_color(rgb(palette::CONTROL_EDGE))
                    .bg(rgba(palette::FILE_DROP_PREVIEW)),
            );
        }
        marks
    }

    pub(super) fn drop_files(
        &mut self,
        scope: &StructureScope,
        dragged: Vec<PathBuf>,
        (point, token): file_drop::DropTarget<Option<PastePoint>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_ghost = None;
        self.file_length = None;
        cx.notify();
        if !self.accept_drop(scope, window, cx) {
            return;
        }
        let Some(path) = file_drop::one_file(dragged, window, cx) else {
            return;
        };
        let Some(point) = point else {
            return;
        };
        if file_drop::has_extension(&path, RECORDING) {
            if let Some(token) = token {
                self.drop_audio(scope.clone(), point, path, token, window, cx);
            } else {
                crate::workbench::files::alert("Drop a WAV recording.", window, cx);
            }
        } else if file_drop::has_extension(&path, SOUND_OBJECT) {
            let scope = scope.clone();
            file_drop::load(
                vec![path],
                window,
                cx,
                |path| file_drop::read_text(path, SOUND_OBJECT),
                move |this, name, result, window, cx| {
                    if !this.accept_drop(&scope, window, cx) {
                        return;
                    }
                    let xml = match result {
                        Ok(xml) => xml,
                        Err(error) => return crate::workbench::files::alert(&error, window, cx),
                    };
                    let value = Transfer::detached(LibraryType::SoundObject, name, xml);
                    match this.library_paste(&point, value, false, window, cx) {
                        Some(request) => this.clipboard_command(request, vec![], cx),
                        None => crate::workbench::files::alert(
                            "The file holds no sound object that can go here.",
                            window,
                            cx,
                        ),
                    }
                },
            );
        } else {
            crate::workbench::files::alert(
                "Drop a WAV recording on a Track, or a .blueObject file on a layer.",
                window,
                cx,
            );
        }
    }
}

/// A preview reads only the header of the regular file being dragged.
fn recording_seconds(path: &Path) -> Option<f64> {
    if !path.is_file() {
        return None;
    }
    let options = Options {
        audio_root: path.parent().map(Path::to_path_buf),
        ..Default::default()
    };
    let media = select_track_audio(path, None, &options).ok()?;
    Some(media.duration_seconds)
}
