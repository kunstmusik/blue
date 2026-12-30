//! Selected Track clip projection and its lower-editor actions.
mod fields;
mod waveform;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use fields::Field;

use super::{Request, SoundObjectEditor};
use crate::{
    project::WaveformPreview,
    style::{palette, unit},
};
use blue_data::{
    project::{AudioClipEdit, AudioClipPatch, AudioClipSpeedMode, TrackClipDetails},
    time::TimeValue,
};
use gpui_kit::{
    component::{
        Disableable, Sizable, Size,
        button::{Button, ButtonVariants},
    },
    prelude::FluentBuilder,
    *,
};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Selection {
    document: String,
    revision: u32,
    epoch: u64,
    target: String,
}

#[derive(Clone)]
pub(in crate::workbench) struct Scope {
    selection: Selection,
    host: AnyWindowHandle,
    root: EntityId,
    presentation: u64,
    // Only waveform gestures pin a detail observation. A reload can replace
    // it at the same path without advancing the project revision.
    waveform: Option<Arc<blue_host::AudioWaveform>>,
}

pub(in crate::workbench) enum Action {
    Preview,
    Edit(AudioClipPatch),
    Nudge(AudioClipPatch, FocusHandle, std::ops::Range<f64>),
    FinishField(EntityId),
}

pub(super) struct State {
    selection: Selection,
    clip: TrackClipDetails,
    granted: bool,
    waveform: Option<WaveformPreview>,
    viewport: waveform::Viewport,
    plot_width: f32,
    cursor_frame: Option<u64>,
    wave_focus: FocusHandle,
    edge_focus: [FocusHandle; 2],
    arrows: [Option<[Subscription; 2]>; 2],
    accepted_range: Option<std::ops::Range<f64>>,
    range_drag: Option<waveform::Gesture>,
    field: Option<fields::Draft>,
    field_error: Option<String>,
}

impl State {
    fn same_source(&self, other: &Self) -> bool {
        self.selection.document == other.selection.document
            && self.selection.target == other.selection.target
            && self.clip.media.path == other.clip.media.path
            && self.granted == other.granted
    }

    fn same_observation(&self, other: &Self) -> bool {
        match (&self.waveform, &other.waveform) {
            (Some(WaveformPreview::Ready(old)), Some(WaveformPreview::Ready(new))) => {
                Arc::ptr_eq(old, new)
            }
            (Some(WaveformPreview::Missing), Some(WaveformPreview::Missing))
            | (Some(WaveformPreview::Unavailable), Some(WaveformPreview::Unavailable))
            | (None, None) => true,
            _ => false,
        }
    }

    fn previewable(&self) -> bool {
        self.granted
            && !self.clip.media.path.is_empty()
            && !matches!(self.waveform, Some(WaveformPreview::Missing))
    }

    fn recording_duration(&self) -> Option<f64> {
        let authored = self.clip.recording_duration_seconds;
        match &self.waveform {
            Some(WaveformPreview::Ready(wave)) => {
                Some(authored.map_or(wave.duration_seconds, |length| {
                    length.min(wave.duration_seconds)
                }))
            }
            _ => authored,
        }
    }

    fn source_end(&self) -> Option<f64> {
        self.clip
            .media
            .source_end_seconds
            .or_else(|| self.recording_duration())
    }

    fn can_calibrate(&self) -> bool {
        let media = &self.clip.media;
        media
            .source_end_seconds
            .or(self.clip.recording_duration_seconds)
            .is_some_and(|end| end > media.source_start_seconds)
    }

    fn diagnostic(&self) -> Option<&'static str> {
        if self.clip.media.path.is_empty() {
            return Some("No audio file selected.");
        }
        if !self.granted {
            return Some("Audio folder access is required to inspect this file.");
        }
        match &self.waveform {
            Some(WaveformPreview::Missing) => {
                Some("Recording missing. Use Relink Audio File on the Score clip.")
            }
            Some(WaveformPreview::Unavailable) => Some("Cannot read the source waveform."),
            Some(WaveformPreview::Ready(_)) => None,
            None => Some("Source waveform has not been loaded."),
        }
    }
}

impl SoundObjectEditor {
    pub(super) fn reset_waveform_focus(&mut self, cx: &mut Context<Self>) {
        if let Some(track) = &mut self.track_clip {
            track.edge_focus = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
            track.cursor_frame = None;
            track.accepted_range = None;
            track.arrows = [None, None];
        }
    }

    pub(in crate::workbench) fn publishing_nudge(
        &mut self,
        scope: &Scope,
        range: Option<std::ops::Range<f64>>,
    ) {
        if let Some(track) = &mut self.track_clip
            && track.selection == scope.selection
        {
            track.accepted_range = range;
        }
    }

    pub(crate) fn has_track_clip(&self) -> bool {
        self.track_clip.is_some()
    }

    pub(super) fn sync_track_clip(&mut self, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let next = project
            .selected_track_clip_document()
            .and_then(|(id, doc)| {
                let selection = Selection {
                    document: doc.document_id().to_owned(),
                    revision: doc.revision(),
                    epoch: project.editor_revision(),
                    target: id.to_owned(),
                };
                let clip = match &self.track_clip {
                    Some(current)
                        if current.selection.document == selection.document
                            && current.selection.revision == selection.revision
                            && current.selection.target == selection.target =>
                    {
                        current.clip.clone()
                    }
                    _ => doc.track_clip_details(id)?,
                };
                let granted = project.track_audio_root().is_some();
                let waveform = granted
                    .then(|| project.waveform_detail(&clip.media.path).cloned())
                    .flatten();
                Some(State {
                    selection,
                    viewport: waveform::Viewport::for_clip(&clip),
                    plot_width: 0.,
                    cursor_frame: None,
                    wave_focus: cx.focus_handle().tab_stop(true),
                    edge_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                    arrows: [None, None],
                    accepted_range: None,
                    range_drag: None,
                    clip,
                    granted,
                    waveform,
                    field: None,
                    field_error: None,
                })
            });
        let prioritize = next.as_ref().is_some_and(|next| next.waveform.is_none());
        let unchanged = self.track_clip.iter().zip(next.iter()).any(|(old, next)| {
            old.selection == next.selection && old.same_source(next) && old.same_observation(next)
        });
        if unchanged || (self.track_clip.is_none() && next.is_none()) {
            if prioritize {
                self.prioritize_track_waveform(cx);
            }
            return;
        }
        let old = self.track_clip.take();
        self.track_clip = next.map(|mut track| {
            if let Some(old) = old.filter(|old| old.same_source(&track)) {
                // Retain the active edge across its own accepted nudge only.
                // Undo, replacement and fresh media lose the old key target.
                let accepted = old.same_observation(&track)
                    && old.selection.revision.checked_add(1) == Some(track.selection.revision)
                    && old.accepted_range.as_ref().is_some_and(|range| {
                        range.start == track.clip.media.source_start_seconds
                            && Some(range.end) == track.clip.media.source_end_seconds
                    });
                if accepted {
                    track.edge_focus = old.edge_focus;
                    track.arrows = old.arrows;
                }
                track.viewport.retain_view(old.viewport);
                track.plot_width = old.plot_width;
                track.wave_focus = old.wave_focus;
                track.field = old.field;
                if !accepted || track.field.is_some() {
                    track.field_error = old.field_error;
                }
            }
            track
        });
        if prioritize {
            self.prioritize_track_waveform(cx);
        }
        cx.notify();
    }

    pub(super) fn prioritize_track_waveform(&self, cx: &mut Context<Self>) {
        if let Some(track) = &self.track_clip
            && self.visible
            && track.granted
            && !track.clip.media.path.is_empty()
            && track.waveform.is_none()
        {
            let path = &track.clip.media.path;
            self.project.update(cx, |project, cx| {
                project.refresh_waveform_detail(path, false, cx);
            });
        }
    }

    fn track_scope(
        &self,
        expected: &Selection,
        presentation: u64,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        if !self.visible
            || self.host != window.window_handle()
            || self.presentation != presentation
            || !self.track_selection_current(expected, cx)
        {
            return None;
        }
        Some(Scope {
            selection: expected.clone(),
            host: self.host,
            root: crate::window_content_id(window, cx)?,
            presentation,
            waveform: None,
        })
    }

    fn waveform_scope(
        &self,
        selection: &Selection,
        presentation: u64,
        displayed: &Arc<blue_host::AudioWaveform>,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        let mut scope = self.track_scope(selection, presentation, window, cx)?;
        if !self.waveform_current(displayed, cx) {
            return None;
        }
        scope.waveform = Some(displayed.clone());
        Some(scope)
    }

    fn waveform_current(&self, displayed: &Arc<blue_host::AudioWaveform>, cx: &App) -> bool {
        let Some(state) = &self.track_clip else {
            return false;
        };
        let detail = self
            .project
            .read(cx)
            .waveform_detail(&state.clip.media.path);
        matches!((&state.waveform, detail),
            (Some(WaveformPreview::Ready(rendered)), Some(WaveformPreview::Ready(current)))
                if Arc::ptr_eq(displayed, rendered) && Arc::ptr_eq(displayed, current))
    }

    fn track_selection_current(&self, selection: &Selection, cx: &App) -> bool {
        let project = self.project.read(cx);
        !project.prompt_active()
            && !self.has_draft(cx)
            && project.editor_revision() == selection.epoch
            && project
                .selected_track_clip_document()
                .is_some_and(|(target, doc)| {
                    target == selection.target
                        && doc.document_id() == selection.document
                        && doc.revision() == selection.revision
                })
    }

    pub(in crate::workbench) fn track_scope_current(
        &self,
        scope: &Scope,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.track_scope(&scope.selection, scope.presentation, window, cx)
            .is_some_and(|current| current.host == scope.host && current.root == scope.root)
            && scope
                .waveform
                .as_ref()
                .is_none_or(|wave| self.waveform_current(wave, cx))
    }

    pub(super) fn render_track_clip(&self, cx: &Context<Self>) -> Option<Div> {
        let state = self.track_clip.as_ref()?;
        let media = &state.clip.media;
        let presentation = self.presentation;
        let selection = state.selection.clone();
        let can_edit = self.project_editable && !self.inspector_pending;
        let waveform = match &state.waveform {
            Some(WaveformPreview::Ready(data)) => Some(data.clone()),
            _ => None,
        };
        let basename = media.path.rsplit(['/', '\\']).next().unwrap_or_default();
        let header = div()
            .flex()
            .flex_none()
            .h(unit(32.))
            .items_center()
            .gap(unit(8.))
            .px(unit(10.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::PANEL_HEADER))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(palette::EMPHASIS))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if basename.is_empty() {
                        "No Audio File".to_owned()
                    } else {
                        basename.to_owned()
                    }),
            )
            .when_some(
                observed_header(&state.waveform),
                |row, (channels, length)| {
                    row.child(
                        div()
                            .flex_none()
                            .px(unit(6.))
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .text_color(rgb(palette::MUTED))
                            .child(channels),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(palette::MUTED))
                            .child(length),
                    )
                },
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "track-clip-preview".into())
                    .child(
                        Button::new("track-clip-preview")
                            .with_size(Size::Small)
                            .outline()
                            .child(crate::style::action_icon(gpui_kit::assets::IconName::Play))
                            .blue_label("Preview")
                            .disabled(!state.previewable() || self.track_field_pending(cx))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                if let Some(scope) =
                                    view.track_scope(&selection, presentation, window, cx)
                                    && view.track_clip.as_ref().is_some_and(State::previewable)
                                {
                                    cx.emit(Request::TrackClip(scope, Action::Preview));
                                }
                            })),
                    ),
            )
            .when(waveform.is_some(), |header| {
                header.child(self.track_zoom_controls(state, cx))
            });
        let speed = [
            (AudioClipSpeedMode::Original, "Original"),
            (AudioClipSpeedMode::Sync, "Sync"),
            (AudioClipSpeedMode::Repitch, "Re-Pitch"),
        ];
        let speed_controls =
            div()
                .flex()
                .flex_wrap()
                .gap(unit(4.))
                .children(speed.map(|(mode, label)| {
                    let selected = media.speed_mode == mode;
                    let selection = state.selection.clone();
                    let can_set = can_edit
                        && !self.track_field_pending(cx)
                        && if mode == AudioClipSpeedMode::Original {
                            media.source_end_seconds.is_some()
                        } else {
                            state.can_calibrate()
                        };
                    let button = Button::new(label)
                        .with_size(Size::Small)
                        .blue_label(label)
                        .aria_selected(selected);
                    let button = if selected {
                        button.primary()
                    } else {
                        button.outline()
                    };
                    div()
                        .debug_selector(move || format!("track-clip-speed-{label}"))
                        .child(button.disabled(!can_set || selected).on_click(cx.listener(
                            move |view, _, window, cx| {
                                if let Some(scope) =
                                    view.track_scope(&selection, presentation, window, cx)
                                    && !view.inspector_pending
                                    && let Some(track) = &view.track_clip
                                {
                                    match view.checked_track_edit(
                                        AudioClipEdit::SetSpeedMode { mode },
                                        track,
                                        cx,
                                    ) {
                                        Ok(patch) => {
                                            cx.emit(Request::TrackClip(scope, Action::Edit(patch)))
                                        }
                                        Err(error) => view.track_field_error(error, cx),
                                    }
                                }
                            },
                        )))
                }));
        let details = div()
            .id("track-clip-fields")
            .flex_none()
            .w(unit(336.))
            .max_w(relative(0.46))
            .overflow_y_scroll()
            .bg(rgb(palette::BACKGROUND))
            .border_r_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .p(unit(8.))
            .flex()
            .flex_col()
            .gap(unit(4.))
            .child(field("Start Time", time(state.clip.start)))
            .child(if Field::Duration.supported(state) {
                self.track_field(Field::Duration, state, can_edit, cx)
            } else {
                field("Duration", time(state.clip.duration))
            })
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .my(unit(3.)),
            )
            .child(row("Speed", speed_controls))
            .child(self.track_field(Field::Beats, state, can_edit, cx))
            .child(self.track_field(Field::Bpm, state, can_edit, cx))
            .child(self.track_field(Field::SourceStart, state, can_edit, cx))
            .child(self.track_field(Field::SourceEnd, state, can_edit, cx))
            .child(field("Fade In", seconds(media.fade_in_seconds)))
            .child(field("Fade Out", seconds(media.fade_out_seconds)))
            .when(media.reverse, |col| {
                col.child(field("Direction", "Reverse".into()))
            });
        Some(
            div()
                .debug_selector(|| "track-clip-editor".into())
                .size_full()
                .flex()
                .flex_col()
                .blue_text(TextRole::Body)
                .child(header)
                .when_some(state.field_error.clone(), |col, error| {
                    col.child(
                        div()
                            .px(unit(8.))
                            .blue_text(TextRole::Body)
                            .id("track-clip-field-error")
                            .debug_selector(|| "track-clip-field-error".into())
                            .role(Role::Status)
                            .text_color(rgb(palette::WARNING))
                            .child(error),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .overflow_hidden()
                        .child(details)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(match waveform {
                                    Some(data) => {
                                        waveform::view(data, state, presentation, can_edit, cx)
                                    }
                                    None => self.track_waveform_status(state, cx),
                                }),
                        ),
                ),
        )
    }

    fn track_waveform_status(&self, state: &State, cx: &Context<Self>) -> Div {
        let path = state.clip.media.path.clone();
        let selection = state.selection.clone();
        let presentation = self.presentation;
        let refreshable = state.granted && !path.is_empty();
        div()
            .debug_selector(|| "track-clip-waveform-status".into())
            .flex_1()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap(unit(4.))
            .px(unit(8.))
            .text_center()
            .text_color(rgb(palette::MUTED))
            .child(state.diagnostic().unwrap_or_default())
            .when(refreshable, |status| {
                status.child(
                    Button::new("track-clip-refresh-waveform")
                        .with_size(Size::Small)
                        .outline()
                        .blue_label("Refresh Waveform")
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if view
                                .track_scope(&selection, presentation, window, cx)
                                .is_some()
                            {
                                view.project.update(cx, |project, cx| {
                                    project.reload_waveform(&path, cx);
                                });
                            }
                        })),
                )
            })
    }
}

fn observed_header(observation: &Option<WaveformPreview>) -> Option<(String, String)> {
    let Some(WaveformPreview::Ready(wave)) = observation else {
        return None;
    };
    let channels = match wave.channels.len() {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        count => format!("{count} ch"),
    };
    let duration = super::super::transport::format::clock(wave.duration_seconds);
    Some((channels, duration))
}

fn row(label: &'static str, value: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(unit(6.))
        .child(div().flex_none().w(unit(80.)).text_right().child(label))
        .child(value.flex_1().min_w_0())
}

fn field(label: &'static str, text: String) -> Div {
    row(
        label,
        div()
            .flex()
            .items_center()
            .min_h(unit(25.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgb(palette::CONTROL_EDGE))
            .px(unit(7.))
            .child(div().truncate().child(text)),
    )
}

fn seconds(value: f64) -> String {
    format!("{value} sec")
}

fn time(value: TimeValue) -> String {
    match value {
        TimeValue::Beats(beats) => format!("{beats} beats"),
        TimeValue::Seconds(value) => seconds(value),
        TimeValue::Time(h, m, s, ms) => format!("{h}:{m:02}:{s:02}.{ms:03}"),
        TimeValue::Frame(frames) => format!("{frames} frames"),
        TimeValue::Bbt(b, bt, t) => format!("{b}.{bt}.{t} BBT"),
        TimeValue::Bbst(b, bt, s, t) => format!("{b}.{bt}.{s}.{t} BBST"),
        TimeValue::Bbf(b, bt, f) => format!("{b}.{bt}.{f:02} BBF"),
    }
}

#[cfg(test)]
mod tests;
