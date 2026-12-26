//! The Score owns media selection and waveform presentation. Its host, placement, selection, project
//! revision and grant must still match after both the picker and the worker.
mod gesture;
pub(in crate::workbench) mod import;
mod stretch;
pub(super) use gesture::{ClipGeometry, ClipGesture};
use import::{ImportGrant, SelectedMedia};

use super::{structure::StructureScope, *};
use crate::project::WaveformPreview;
use blue_data::project::{AudioClipEdit, AudioClipMediaView};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Copy)]
enum MediaChoice {
    Create { start_beat: f64 },
    Relink,
}

struct MediaRequest {
    choice: MediaChoice,
    scope: StructureScope,
    target: String,
    copy_target: Option<(String, u32)>,
    grant: ImportGrant,
    token: Arc<AtomicBool>,
    /// Released on a layer rather than chosen from its menu.
    dropped: bool,
}

pub(super) fn add_audio_item(
    menu: PopupMenu,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
    target: String,
    start_beat: f64,
) -> PopupMenu {
    menu.item(
        PopupMenuItem::element(|_, _| {
            crate::style::popup::label("Add AudioClip…")
                .debug_selector(|| "score-add-audio-clip".into())
        })
        .accessibility_label("Add AudioClip…")
        .on_click(move |_, window, cx| {
            let _ = timeline.update(cx, |view, cx| {
                if view.structure_generation == generation
                    && view.structure_current(&scope, window, cx)
                {
                    view.pick_audio(
                        scope.clone(),
                        target.clone(),
                        MediaChoice::Create { start_beat },
                        window,
                        cx,
                    );
                }
            });
        }),
    )
}

pub(super) fn clip_media_items(
    menu: PopupMenu,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
    target: String,
    cx: &App,
) -> PopupMenu {
    let menu = stretch::items(menu, &timeline, &scope, generation, &target, cx);
    let refresh_view = timeline.clone();
    let refresh_scope = scope.clone();
    let refresh_target = target.clone();
    menu.item(
        PopupMenuItem::element(|_, _| {
            crate::style::popup::label("Relink Audio File…")
                .debug_selector(|| "score-relink-audio".into())
        })
        .accessibility_label("Relink Audio File…")
        .on_click(move |_, window, cx| {
            let _ = timeline.update(cx, |view, cx| {
                if view.structure_generation == generation
                    && view.structure_current(&scope, window, cx)
                {
                    view.pick_audio(
                        scope.clone(),
                        target.clone(),
                        MediaChoice::Relink,
                        window,
                        cx,
                    );
                }
            });
        }),
    )
    .item(
        PopupMenuItem::element(|_, _| crate::style::popup::label("Refresh Waveform"))
            .accessibility_label("Refresh Waveform")
            .on_click(move |_, window, cx| {
                let _ = refresh_view.update(cx, |view, cx| {
                    if view.structure_generation == generation
                        && view.structure_current(&refresh_scope, window, cx)
                        && let Some(clip) = view.track_clip(&refresh_target)
                    {
                        view.project.update(cx, |project, cx| {
                            project.reload_waveform(&clip.media.path, cx);
                        });
                    }
                });
            }),
    )
}

impl Timeline {
    pub(super) fn track_clip(&self, target: &str) -> Option<&TimelineClip> {
        self.groups
            .iter()
            .filter(|group| group.kind == "tracks")
            .flat_map(|group| &group.layers)
            .flat_map(|layer| &layer.clips)
            .find(|clip| clip.key.to_opaque_id() == target)
    }

    /// Fix what an import may use and replace, or say why it cannot start.
    fn media_request(
        &mut self,
        scope: StructureScope,
        target: String,
        choice: MediaChoice,
        drop_token: Option<Arc<AtomicBool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<MediaRequest> {
        let Some(grant) = ImportGrant::capture(self.project.read(cx)) else {
            crate::workbench::files::alert(
                "Open the project with access to its audio folder before choosing a recording.",
                window,
                cx,
            );
            return None;
        };
        let owner = self.owner.upgrade()?;
        if !self.media_target_exists(&target, choice)
            || owner.read(cx).picking
            || owner.read(cx).competing_project_draft(cx)
            || self.inline_draft_blocked(cx)
        {
            return None;
        }
        Some(MediaRequest {
            choice,
            scope,
            target,
            copy_target: self.track_copy_target.clone(),
            dropped: drop_token.is_some(),
            grant,
            token: drop_token.unwrap_or_else(|| self.audio_picker.begin(window.window_handle())),
        })
    }

    fn pick_audio(
        &mut self,
        scope: StructureScope,
        target: String,
        choice: MediaChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request) = self.media_request(scope, target, choice, None, window, cx) else {
            return;
        };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.update(cx, |owner, _| owner.picking = true);
        let owner = owner.downgrade();
        let project_folder = self
            .project
            .read(cx)
            .directory()
            .map(std::path::Path::to_path_buf);
        let (spec, starting_folder) = match choice {
            MediaChoice::Create { .. } => (crate::file_dialog::specs::TRACK_AUDIO_ADD, None),
            MediaChoice::Relink => {
                let current = self.track_clip(&request.target).and_then(|clip| {
                    crate::file_dialog::resolve_current_path(
                        &clip.media.path,
                        project_folder.as_deref(),
                    )
                    .map(crate::file_dialog::existing_or_parent_dir)
                });
                (crate::file_dialog::specs::TRACK_AUDIO_RELINK, current)
            }
        };
        let picker = crate::file_dialog::open_paths(
            spec.request()
                .starting_folder(starting_folder)
                .project_folder(project_folder),
            window,
            cx,
        );
        let host = window.window_handle();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |timeline, cx| {
            let result = picker.await;
            let _ = owner.update(cx, |owner, cx| {
                owner.picking = false;
                cx.notify();
            });
            let current = host.update(cx, |_, window, cx| {
                timeline
                    .upgrade()
                    .is_some_and(|view| view.read(cx).media_request_current(&request, window, cx))
            });
            if !matches!(current, Ok(true)) {
                return;
            }
            let result = match result {
                Ok(Some(paths)) if paths.len() == 1 => {
                    let grant = request.grant.clone();
                    let token = request.token.clone();
                    executor
                        .spawn(async move { grant.load(&paths[0], token) })
                        .await
                }
                Ok(_) => return,
                Err(error) => Err(error.to_string()),
            };
            let _ = host.update(cx, |_, window, cx| {
                if let Some(view) = timeline.upgrade() {
                    Self::finish_media_request(&view, request, result, window, cx);
                }
            });
        })
        .detach();
    }

    /// A recording released on a Track layer. The drop authorizes this one
    /// file exactly as choosing it does.
    pub(super) fn drop_audio(
        &mut self,
        scope: StructureScope,
        point: PastePoint,
        path: PathBuf,
        token: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choice = MediaChoice::Create {
            start_beat: point.start,
        };
        if !self.media_target_exists(&point.layer, choice) {
            crate::workbench::files::alert(
                "Drop a recording on a Track layer of the root Score.",
                window,
                cx,
            );
            return;
        }
        let Some(request) = self.media_request(scope, point.layer, choice, Some(token), window, cx)
        else {
            return;
        };
        let grant = request.grant.clone();
        let token = request.token.clone();
        let executor = cx.background_executor().clone();
        cx.spawn_in(window, async move |timeline, cx| {
            let result = executor
                .spawn(async move { grant.load(&path, token) })
                .await;
            let _ = cx.update(|window, cx| {
                if let Some(view) = timeline.upgrade() {
                    Self::finish_media_request(&view, request, result, window, cx);
                }
            });
        })
        .detach();
    }

    fn media_target_exists(&self, target: &str, choice: MediaChoice) -> bool {
        match choice {
            MediaChoice::Create { .. } => {
                self.path.is_empty()
                    && self
                        .groups
                        .iter()
                        .filter(|group| group.kind == "tracks")
                        .flat_map(|group| &group.layers)
                        .any(|layer| layer.key.to_opaque_id() == target)
            }
            MediaChoice::Relink => self.track_clip(target).is_some(),
        }
    }

    fn media_request_current(&self, request: &MediaRequest, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        // A drop names its layer and beat, so a new selection does not matter.
        !request.token.load(Ordering::Acquire)
            && request.grant.current(project)
            && if request.dropped {
                self.drop_document_current(&request.scope, window, cx)
            } else {
                project.prompt_epoch() == request.grant.prompt
                    && self.track_copy_target == request.copy_target
                    && self.structure_current(&request.scope, window, cx)
            }
            && self.media_target_exists(&request.target, request.choice)
            && self
                .owner
                .upgrade()
                .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
    }

    fn finish_media_request(
        view: &Entity<Self>,
        request: MediaRequest,
        result: Result<SelectedMedia, String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if request.dropped
            && (request.token.load(Ordering::Acquire)
                || !view.update(cx, |timeline, cx| {
                    timeline.accept_drop(&request.scope, window, cx)
                }))
        {
            return;
        }
        let timeline = view.read(cx);
        if !timeline.media_request_current(&request, window, cx) {
            // The layer or the audio grant went while the document stayed.
            if request.dropped && timeline.drop_document_current(&request.scope, window, cx) {
                crate::workbench::file_drop::refuse(
                    crate::workbench::file_drop::SCORE_CHANGED,
                    window,
                    cx,
                );
            }
            return;
        }
        let project = timeline.project.clone();
        let owner = timeline.owner.clone();
        view.update(cx, |timeline, _| timeline.audio_picker.cancel());
        let result = result.and_then(|media| {
            media
                .adopt(|media, name| {
                    let Some(history) = project.read(cx).history() else {
                        return false;
                    };
                    let edit = match request.choice {
                        MediaChoice::Create { start_beat } => AudioClipEdit::Create {
                            name,
                            path: media.path,
                            channels: media.channels,
                            duration_seconds: media.duration_seconds,
                            start_beat,
                        },
                        MediaChoice::Relink => AudioClipEdit::Relink {
                            path: media.path,
                            channels: media.channels,
                            duration_seconds: media.duration_seconds,
                        },
                    };
                    let op = ProjectOperation::AudioClip(
                        history
                            .document()
                            .audio_clip_patch(request.target.clone(), edit),
                    );
                    owner
                        .update(cx, |owner, cx| {
                            owner.apply_project_command(op.into(), window, cx)
                        })
                        .unwrap_or(false)
                })
                .map_err(|error| error.to_string())
        });
        if let Err(error) = result {
            crate::workbench::files::alert(&format!("Cannot use audio file. {error}"), window, cx);
        }
    }

    pub(super) fn audio_clip_tooltip(&self, clip: &TimelineClip, cx: &App) -> Option<&'static str> {
        match self.project.read(cx).waveform(&clip.media.path) {
            Some(WaveformPreview::Missing) => {
                Some("Recording missing. Use Relink Audio File to select a replacement.")
            }
            Some(WaveformPreview::Ready(data)) if data.sampled => {
                Some("This waveform samples portions of the recording. Some peaks may be absent.")
            }
            _ => None,
        }
    }

    pub(super) fn audio_clip_bar(
        &self,
        clip: &TimelineClip,
        bounds: (f64, f64),
        media: &AudioClipMediaView,
        selected: bool,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let project = self.project.read(cx);
        let preview = project.waveform(&media.path);
        let label = match preview {
            Some(WaveformPreview::Missing) => format!("{} (missing audio)", clip.name),
            Some(WaveformPreview::Ready(data)) if data.sampled => {
                format!("{} (sampled waveform)", clip.name)
            }
            _ => clip.name.clone(),
        };
        let body = match (
            preview,
            project.transport().and_then(|t| t.track_audio_clock()),
        ) {
            (Some(WaveformPreview::Ready(data)), Some(clock)) => Some(
                waveform(
                    data.clone(),
                    media.clone(),
                    bounds,
                    clock,
                    bar::wave_color(clip.color, selected),
                )
                .into_any_element(),
            ),
            _ => None,
        };
        bar::with_body(clip.color, selected, label, body)
    }
}

fn waveform(
    data: Arc<blue_host::AudioWaveform>,
    media: AudioClipMediaView,
    (start, duration): (f64, f64),
    clock: Arc<blue_data::time::TempoMap>,
    color: Hsla,
) -> impl IntoElement {
    div().absolute().inset_0().overflow_hidden().child(
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let width = f32::from(bounds.size.width);
                let visible = window.content_mask().bounds;
                if bounds.right() < visible.left() || bounds.left() > visible.right() {
                    return;
                }
                let steps = width.ceil().clamp(1., 256.) as usize;
                let line_width = bounds.size.width / steps as f32;
                let height = bounds.size.height / data.channels.len() as f32;
                let first_second = clock.beats_to_seconds(start);
                let mut previous_second = 0.;
                for step in 0..steps {
                    let from = step as f64 / steps as f64;
                    let through = (step + 1) as f64 / steps as f64;
                    let end_second =
                        clock.beats_to_seconds(start + through * duration) - first_second;
                    let source = media.source_ranges(
                        from..through,
                        previous_second..end_second,
                        data.duration_seconds,
                    );
                    previous_second = end_second;
                    for channel in 0..data.channels.len() {
                        let Some((low, high)) = data.peaks(channel, &source) else {
                            continue;
                        };
                        let top = height * (channel as f32 + 0.5 - high * 0.45);
                        let amplitude = height * ((high - low) * 0.45);
                        window.paint_quad(fill(
                            Bounds::new(
                                bounds.origin + point(line_width * step as f32, top),
                                size(line_width, amplitude.max(px(1.))),
                            ),
                            color,
                        ));
                    }
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}
