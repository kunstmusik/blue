//! The Score owns the relink request. Its host, placement, selection, project
//! revision and grant must still match after both the picker and the worker.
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

#[derive(Default)]
pub(super) struct RelinkPicker(Option<(AnyWindowHandle, Arc<AtomicBool>)>);

impl RelinkPicker {
    fn begin(&mut self, host: AnyWindowHandle) -> Arc<AtomicBool> {
        self.cancel();
        let token = Arc::new(AtomicBool::new(false));
        self.0 = Some((host, token.clone()));
        token
    }

    pub(super) fn host_changed(&mut self, host: Option<AnyWindowHandle>) {
        if self
            .0
            .as_ref()
            .is_some_and(|(active, _)| Some(*active) != host)
        {
            self.cancel();
        }
    }

    fn cancel(&mut self) {
        if let Some((_, token)) = self.0.take() {
            token.store(true, Ordering::Release);
        }
    }
}

impl Drop for RelinkPicker {
    fn drop(&mut self) {
        self.cancel();
    }
}

struct Relink {
    scope: StructureScope,
    target: String,
    copy_target: Option<(String, u32)>,
    prompt: Option<u64>,
    root: PathBuf,
    project_file: Option<PathBuf>,
    token: Arc<AtomicBool>,
}

pub(super) fn clip_media_items(
    menu: PopupMenu,
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
    target: String,
) -> PopupMenu {
    let refresh_view = timeline.clone();
    let refresh_scope = scope.clone();
    let refresh_target = target.clone();
    menu.item(
        PopupMenuItem::element(|_, _| {
            div()
                .debug_selector(|| "score-relink-audio".into())
                .child("Relink Audio File…")
        })
        .accessibility_label("Relink Audio File…")
        .on_click(move |_, window, cx| {
            let _ = timeline.update(cx, |view, cx| {
                if view.structure_generation == generation
                    && view.structure_current(&scope, window, cx)
                {
                    view.relink_audio(scope.clone(), target.clone(), window, cx);
                }
            });
        }),
    )
    .item(
        PopupMenuItem::element(|_, _| div().child("Refresh Waveform"))
            .accessibility_label("Refresh Waveform")
            .on_click(move |_, window, cx| {
                let _ = refresh_view.update(cx, |view, cx| {
                    if view.structure_generation == generation
                        && view.structure_current(&refresh_scope, window, cx)
                        && let Some(clip) = view.track_clip(&refresh_target)
                    {
                        view.project.update(cx, |project, cx| {
                            project.refresh_waveforms(Some(&clip.media.path), cx);
                        });
                    }
                });
            }),
    )
}

impl Timeline {
    fn track_clip(&self, target: &str) -> Option<&TimelineClip> {
        self.groups
            .iter()
            .filter(|group| group.kind == "tracks")
            .flat_map(|group| &group.layers)
            .flat_map(|layer| &layer.clips)
            .find(|clip| clip.key.to_opaque_id() == target)
    }

    fn relink_audio(
        &mut self,
        scope: StructureScope,
        target: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let Some(root) = project.track_audio_root().map(PathBuf::from) else {
            crate::workbench::files::alert(
                "Open the project with access to its audio folder before relinking a recording.",
                window,
                cx,
            );
            return;
        };
        let project_file = project.path().map(PathBuf::from);
        if project_file.is_some()
            && project
                .project_properties()
                .is_some_and(|p| p.copy_to_media)
        {
            crate::workbench::files::alert(
                "Turn off Copy Imported Media in Project Properties to reference an existing recording.",
                window,
                cx,
            );
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if self.track_clip(&target).is_none()
            || owner.read(cx).picking
            || owner.read(cx).competing_project_draft(cx)
            || self.inline_draft_blocked(cx)
        {
            return;
        }
        let request = Relink {
            scope,
            target,
            copy_target: self.track_copy_target.clone(),
            prompt: project.prompt_epoch(),
            root,
            project_file,
            token: self.audio_picker.begin(window.window_handle()),
        };
        owner.update(cx, |owner, _| owner.picking = true);
        let owner = owner.downgrade();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Relink Audio File".into()),
        });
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
                    .is_some_and(|view| view.read(cx).relink_current(&request, window, cx))
            });
            if !matches!(current, Ok(true)) {
                return;
            }
            let result = match result {
                Ok(Ok(Some(paths))) if paths.len() == 1 => {
                    let options = blue_host::Options {
                        audio_root: Some(request.root.clone()),
                        cancelled: request.token.clone(),
                        ..Default::default()
                    };
                    let project_file = request.project_file.clone();
                    executor
                        .spawn(async move {
                            blue_host::select_track_audio(
                                &paths[0],
                                project_file.as_deref(),
                                &options,
                            )
                            .map_err(|err| err.to_string())
                        })
                        .await
                }
                Ok(Ok(_)) => return,
                Ok(Err(error)) => Err(error.to_string()),
                Err(error) => Err(error.to_string()),
            };
            let _ = host.update(cx, |_, window, cx| {
                let _ = timeline.update(cx, |view, cx| {
                    view.finish_relink(request, result, window, cx)
                });
            });
        })
        .detach();
    }

    fn relink_current(&self, request: &Relink, window: &Window, cx: &App) -> bool {
        let project = self.project.read(cx);
        !request.token.load(Ordering::Acquire)
            && self.track_copy_target == request.copy_target
            && project.prompt_epoch() == request.prompt
            && project.track_audio_root() == Some(request.root.as_path())
            && project.path() == request.project_file.as_deref()
            && self.structure_current(&request.scope, window, cx)
            && self.track_clip(&request.target).is_some()
            && self
                .owner
                .upgrade()
                .is_some_and(|owner| !owner.read(cx).competing_project_draft(cx))
    }

    fn finish_relink(
        &mut self,
        request: Relink,
        result: Result<blue_host::TrackAudioFile, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.relink_current(&request, window, cx) {
            return;
        }
        self.audio_picker.cancel();
        match result {
            Ok(media) => {
                let Some(history) = self.project.read(cx).history() else {
                    return;
                };
                let patch = history.document().audio_clip_patch(
                    request.target,
                    AudioClipEdit::Relink {
                        path: media.path,
                        channels: media.channels,
                        duration_seconds: media.duration_seconds,
                    },
                );
                cx.emit(ProjectOperation::AudioClip(patch));
            }
            Err(error) => crate::workbench::files::alert(
                &format!("Cannot relink audio file. {error}"),
                window,
                cx,
            ),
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
        selected: bool,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let project = self.project.read(cx);
        let preview = project.waveform(&clip.media.path);
        let label = match preview {
            Some(WaveformPreview::Missing) => format!("{} (missing audio)", clip.name),
            Some(WaveformPreview::Ready(data)) if data.sampled => {
                format!("{} (sampled waveform)", clip.name)
            }
            _ => clip.name.clone(),
        };
        let body = match (preview, project.transport()) {
            (Some(WaveformPreview::Ready(data)), Some(clock)) => Some(
                waveform(
                    data.clone(),
                    clip.media.clone(),
                    bounds,
                    clock.project_time_context(),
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
    clock: Arc<blue_data::time::TimeContext>,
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
                let first_second = clock.seconds_at_beat(start);
                let mut previous_second = 0.;
                for step in 0..steps {
                    let from = step as f64 / steps as f64;
                    let through = (step + 1) as f64 / steps as f64;
                    let end_second =
                        clock.seconds_at_beat(start + through * duration) - first_second;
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
