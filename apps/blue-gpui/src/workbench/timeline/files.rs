//! Files released on Score rows: a recording on a Track layer, or a saved
//! sound object on any layer. The ghost follows Electron's Track drop preview.
use super::{structure::StructureScope, *};
use crate::workbench::{file_drop, file_manager::FileDrag, library_transfer::Transfer};
use blue_host::libraries::LibraryType;
use blue_host::{Options, select_track_audio};
use std::path::{Path, PathBuf};

const RECORDING: &[&str] = &["wav"];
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
    path: PathBuf,
    beats: Option<f64>,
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
                    let dragged = event.drag(cx).paths().to_vec();
                    let at = (event.bounds, event.event.position);
                    this.hover_file(&external, axis, at, &dragged, window, cx);
                },
            ))
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<FileDrag>, window, cx| {
                    let dragged = vec![event.drag(cx).0.path.clone()];
                    let at = (event.bounds, event.event.position);
                    if at.0.contains(&at.1) {
                        this.measure_recording(&dragged[0], cx);
                    }
                    this.hover_file(&layer, axis, at, &dragged, window, cx);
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
                beats: self
                    .file_length
                    .as_ref()
                    .filter(|length| dragged == std::slice::from_ref(&length.path))
                    .and_then(|length| length.beats)
                    .unwrap_or(GHOST_BEATS),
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

    /// Read a dragged recording's length on a worker, once for each path.
    fn measure_recording(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !file_drop::has_extension(path, RECORDING)
            || self.file_length.as_ref().is_some_and(|l| l.path == path)
        {
            return;
        }
        self.file_length = Some(FileLength {
            path: path.to_owned(),
            beats: None,
        });
        let path = path.to_owned();
        let source = path.clone();
        let worker = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let seconds = worker
                .spawn(async move { recording_seconds(&source) })
                .await;
            let _ = view.update(cx, |view, cx| view.measured(&path, seconds, cx));
        })
        .detach();
    }

    /// An answer for a path the pointer no longer carries changes nothing.
    pub(super) fn measured(&mut self, path: &Path, seconds: Option<f64>, cx: &mut Context<Self>) {
        let beats = seconds
            .zip(self.project.read(cx).transport())
            .map(|(seconds, transport)| transport.project_beat_at(seconds))
            .filter(|beats| beats.is_finite() && *beats > 0.);
        let Some(length) = self.file_length.as_mut().filter(|l| l.path == path) else {
            return;
        };
        length.beats = beats;
        if let Some((ghost, beats)) = self.file_ghost.as_mut().zip(beats) {
            ghost.beats = beats;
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
                    .min_w(px(4.))
                    .rounded(unit(2.))
                    .border_1()
                    .border_color(rgba(0xffffff66))
                    .bg(rgba(0x7373734d)),
            );
        }
        marks
    }

    pub(super) fn drop_files(
        &mut self,
        scope: &StructureScope,
        layer: String,
        dragged: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_ghost = None;
        cx.notify();
        if !self.accept_drop(scope, window, cx) {
            return;
        }
        let Some(path) = file_drop::one_file(dragged, window, cx) else {
            return;
        };
        let x = window.mouse_position().x;
        let Some(point) = self.paste_point(scope.axis, layer, x, window, cx) else {
            return;
        };
        if file_drop::has_extension(&path, RECORDING) {
            self.drop_audio(scope.clone(), point.layer, point.start, path, window, cx);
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
    let path = path.canonicalize().ok()?;
    if !path.is_file() {
        return None;
    }
    let options = Options {
        audio_root: path.parent().map(Path::to_path_buf),
        ..Default::default()
    };
    let media = select_track_audio(&path, None, &options).ok()?;
    Some(media.duration_seconds)
}
