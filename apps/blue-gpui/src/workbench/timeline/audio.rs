//! The Score owns media selection and waveform presentation. Its host, placement, selection, project
//! revision and grant must still match after both the picker and the worker.
mod consent;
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

/// Publish only placement sources. The keyed projection deliberately omits
/// private originals and unplaced library entries.
pub(super) fn sync_frozen_sources(
    groups: &[TimelineGroup],
    editor: &Entity<ProjectEditor>,
    cx: &mut App,
) {
    fn collect<'a>(
        layers: &'a [TimelineLayer],
        seen: &mut HashSet<&'a str>,
        paths: &mut Vec<String>,
    ) {
        for object in layers.iter().flat_map(|layer| &layer.objects) {
            if let Some((path, _)) = &object.frozen_wave
                && !path.trim().is_empty()
                && seen.insert(path)
            {
                paths.push(path.clone());
            }
            collect(&object.layers, seen, paths);
        }
    }
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for group in groups {
        collect(&group.layers, &mut seen, &mut paths);
    }
    editor.update(cx, |editor, cx| editor.set_frozen_paths(paths, cx));
}

impl Timeline {
    pub(super) fn frozen_source(&self, target: &str, cx: &App) -> Option<String> {
        self.project.read(cx).audio_grant()?;
        self.sections()
            .into_iter()
            .flat_map(|section| section.layers)
            .flat_map(|layer| &layer.objects)
            .find(|object| object.key.to_opaque_id() == target)?
            .frozen_wave
            .as_ref()
            .map(|(path, _)| path.clone())
            .filter(|path| !path.trim().is_empty())
    }

    pub(super) fn object_bar(
        &self,
        item: &TimelineObject,
        selected: bool,
        mut label: String,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let body = item.frozen_wave.as_ref().and_then(|(path, channels)| {
            let project = self.project.read(cx);
            let data = match project.waveform(path)? {
                WaveformPreview::Ready(data)
                    if matches!(data.channels.len(), 1 | 2)
                        && Some(data.channels.len() as i64) == *channels =>
                {
                    data
                }
                WaveformPreview::Missing => {
                    label.push_str(" (missing audio)");
                    return None;
                }
                WaveformPreview::Ready(_) | WaveformPreview::Unavailable => {
                    label.push_str(" (audio unavailable)");
                    return None;
                }
            };
            if data.sampled {
                label.push_str(" (sampled waveform)");
            }
            let transport = project.transport()?;
            let clock = transport.project_time_context();
            let bounds = self.placement_bounds(item);
            let bounds = if self.multi.active() {
                self.multi.bounds(&item.key.to_opaque_id(), bounds)
            } else {
                bounds
            };
            Some(
                div()
                    .absolute()
                    .inset_0()
                    .debug_selector(|| "score-frozen-waveform".into())
                    .child(waveform(
                        data.clone(),
                        None,
                        bounds,
                        move |beat| clock.seconds_at_beat(beat),
                        frozen_span(transport, bounds, data.duration_seconds),
                        bar::frozen_wave_color(item.color, selected),
                    ))
                    .into_any_element(),
            )
        });
        bar::with_body(item.color, selected, label, body)
    }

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
        let project = self.project.read(cx);
        if matches!(choice, MediaChoice::Create { .. }) && project.track_audio_root().is_none() {
            let Some(file) = project.path().map(PathBuf::from) else {
                crate::workbench::files::alert(
                    "Save the project before choosing an audio folder.",
                    window,
                    cx,
                );
                return;
            };
            self.request_import_folder(file, scope, target, choice, window, cx);
            return;
        }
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
                    Some(media.clone()),
                    bounds,
                    move |beat| clock.beats_to_seconds(beat),
                    1.,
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
    media: Option<AudioClipMediaView>,
    (start, duration): (f64, f64),
    seconds: impl Fn(f64) -> f64 + 'static,
    span: f64,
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
                let first_second = seconds(start);
                let mut previous_second = 0.;
                for step in 0..steps {
                    let fraction = column_fraction(span, step, steps);
                    if fraction <= 0. {
                        break;
                    }
                    let from = step as f64 / steps as f64;
                    let through = (step + 1) as f64 / steps as f64;
                    let end_second = seconds(start + through * duration) - first_second;
                    let elapsed = previous_second..end_second;
                    let source = match &media {
                        Some(media) => {
                            media.source_ranges(from..through, elapsed, data.duration_seconds)
                        }
                        None => [frozen_interval(elapsed, data.duration_seconds), None],
                    };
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
                                size(line_width * fraction, amplitude.max(px(1.))),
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

/// Frozen playback starts at source zero and never loops a short recording.
fn frozen_interval(elapsed: std::ops::Range<f64>, length: f64) -> Option<std::ops::Range<f64>> {
    let range = elapsed.start.max(0.)..elapsed.end.min(length);
    (!range.is_empty()).then_some(range)
}

#[core::prelude::v1::test]
fn frozen_waveform_uses_elapsed_time_without_stretch_or_wrap() {
    assert_eq!(frozen_interval(0.5..0.75, 5.), Some(0.5..0.75));
    assert_eq!(frozen_interval(4.9..5.1, 5.), Some(4.9..5.));
    assert_eq!(frozen_interval(5.0..5.1, 5.), None);
}

/// The last column may straddle a tempo change. Invert the same project
/// clock instead of treating that column's elapsed seconds as linear.
fn frozen_span(transport: &Transport, (start, duration): (f64, f64), length: f64) -> f64 {
    if duration <= 0. {
        return 0.;
    }
    let end = transport.project_beat_at(transport.project_seconds_at(start) + length);
    ((end - start) / duration).clamp(0., 1.)
}

fn column_fraction(span: f64, step: usize, steps: usize) -> f32 {
    (span * steps as f64 - step as f64).clamp(0., 1.) as f32
}

#[core::prelude::v1::test]
fn frozen_waveform_clips_a_wide_final_column_across_a_tempo_change() {
    let xml = crate::test_support::TARGETS.replacen(
        "<score>",
        r#"<score><timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="60" curve="CONSTANT"/>
            <tempoPoint beat="3.5" tempo="120"/>
        </tempoMap></timeContext>"#,
        1,
    );
    let mut doc = blue_data::project::ProjectDocument::default();
    assert!(doc.load_xml(&xml, "wave.blue", "wave").ok);
    // Starting at beat 2, 1.625 seconds finish at beat 3.75. With a
    // 25,600 pixel bar and 256 bins this lands 75 pixels into bin two.
    let span = frozen_span(&doc.transport().unwrap(), (2., 256.), 1.625);
    assert_eq!(column_fraction(span, 0, 256), 1.);
    assert_eq!(column_fraction(span, 1, 256) * 100., 75.);
    assert_eq!(column_fraction(span, 2, 256), 0.);
}
